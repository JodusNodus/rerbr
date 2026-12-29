# Gameplay sound

How 1.02 makes its in-race sound and how `crates/rbr-sound` reproduces it. Addresses are `RichardBurnsRally_SSE.exe`
1.02. File layouts (`audio.dat`, audio inis, `.eng`, FMOD banks): [formats.md](formats.md). The code's doc comments
carry formulas and constants. Detail: rbr-recomp `notes/sound.md`, `notes/marks-sound-ghost.md` section 2.

## Sound sources in play (2026-12-29)

- `CarBank::embedded` supplies every drive, replay and video, including the mix defaults. The old partial replacements and
  development switch are gone. Six seconds of the gravel Impreza 03 drive render byte-identically with `audio.dat` and
  `audio.ini` present, missing or broken. Earlier comparisons below describe the banks at the time.
- `default_bank::for_car` tries the car's loops or optional FMOD bank, then the engine family from its spec or pack.
  Without that data the stock `Cars.ini` slots pick the MG ZR's race four (2), the Imprezas' flat four (5 and 7) or a
  two-litre turbo four. This is a guess for a replaced slot. Co-driver packs remain selectable.
- `Player::load_school` reads the English rally school speech from `audio.dat` on a lesson only. Outside the game,
  `CarBank::install_only` serves the listening page and explicit `rbr-sound --retail` or `--no-fmod` comparisons.
- `grind.rs` plays the H-shifter's missed shift under Gears: a bite as the lever meets the gear, a loop while it is held
  and the last strikes as it lets go. All are cut from six recordings of a real gearbox spun by hand and jammed into gear
  (Freesound, CC0), as runs of tooth strikes in their recorded order and spacing (`scripts/make-grind-set.py`). A synth and
  ElevenLabs loops, also one moved to the tone of RSF's `Shifter_Error.wav`, sounded made (user, 2026-12-29): no equaliser
  or limiter on these. The strikes 26 ms apart and played at 0.82 for a dog box, 13.5 ms for a synchro, the contact rate
  moving the playback rate by its 0.4th power, the 5 kHz shell in the car and the levels are guesses.
  Old replay headers can still name an external WAV. The viewer ignores that path.
- [HondaPro Kevin’s Civic Type R](https://www.youtube.com/watch?v=N_L3ClZraQQ) grinding into second at 6.7 and 16.4 s
  has peaks near 250 and 320 Hz. In the two 260 ms windows from 6.73 and 16.35 s, 700–1400 Hz sits 23 and 22 dB below
  180–350 Hz (Hann window, power summed by band). This guides the tone only. The cabin and engine are in the recording
  and a rally dog box may differ. No audio from it is used.

## Missed shifts on real cars

The cabin microphone hears the engine, lever and case together. These gaps separate audible bursts during a shift.
The tooth rate remains unknown. `~/rerbr-dev/references/grinds/` holds the
measurements and offline listening sketches. Their levels, decay and variation are guesses.

- Dog box, [Audi S2 missing fourth](https://www.youtube.com/watch?v=mp9V3aImHKg&t=13s). A low knock then a lighter tap,
  with 3–7.1 kHz peaks at 14.036 and 14.106 s. Use the short pair for the attack. The rev flare belongs to the engine.
- Synchromesh, [WRX STI into fourth](https://www.youtube.com/watch?v=sc0S5hUcDkg&t=44s). A sharp crunch with 2.5–7.9 kHz
  peaks at 45.548 and 45.602 s. The owner reports a fourth gear and synchro replacement cured it.
- Synchromesh, [TKO-600 missing third](https://www.youtube.com/watch?v=ppGTVLpDTk4&t=54s). Two longer scrapes with
  1.5–7.1 kHz peaks at 55.924 and 56.149 s. The peaks are 225 ms apart in this attempt.
- Timing checks only. The [Jerico H-pattern](https://www.youtube.com/watch?v=m8kd947Xi-Q&t=39s) recording clips heavily
  and the engine masks much of the [PPG dog box](https://www.youtube.com/watch?v=q5fV9VbeR10&t=25s). A sustained
  dog-box grind in a rally car is still unverified.

## Architecture

Layers in `lib.rs` (models, mixer, `device`, `Player`), the mixer's rules in `mixer/mod.rs` (queue, limit, master
gain, limiter, ours-divergences), distances in `world.rs`. Ours on top: the frame's `Context` from the host, the
extras' table and the cues that play them ("Extras, cues and the frame context"). The model is NGP 7.4.778's; FMOD banks are
modelled only for cars that have one (`fmod`). The pipeline never writes physics or gameplay state.

**One state of the car, whatever drives it**: the sound reads CAR1 (`rbr_recording::car::CarState`), the same record the HUD, the
picture, the telemetry and the wheel's lights read, in named values and real units. The physical car fills it from its own state
(`physical/state.rs`), NGP's words become it in one place (`rbr_physics::step::read::car_record`), and `rbr-sound` cannot tell which it
was. A new thing to hear of the car is a field there and a line in each writer, not a record of its own. The step's fires and
co-driver calls are SIG1's, the race's clock RAC1's. `Contact::slide` is 0 rolling, 1 at the peak of the grip, 2 sliding: 1.02's grip
word is `0.75 * slide + 0.5`, and thresholds given in it below are kept in slides in `tyre.rs`.

- Sound limit evidence: tanner in the car plays 1431 of 1607 gravel hits at 32 against 604 at 16 (not in code).
- A gain is `SOUNDDEF` volume times amp times a player option (ours: a lever, "Volumes"); volumes are linear amplitude (`SetVol` 0x4d2740).
- The 30 ms sound thread never runs (not in code); the in-car flag is the viewer's bonnet and cockpit views.

- `rbr-sound --replay FILE.rrp` renders a saved replay's sound offline (its own stepping command, back to back): the
  way to hear a change on a drive the user made.
- Offline replay video uses `Player::offline` at 44100 Hz, sharing the live player's bank, custom co-driver and FMOD
  setup; `Player::render` fills stereo samples without an audio device, clocked by the replay's answered periods.

## Output (ours, 2026-12-25)

`device.rs`, on cpal: the system's default output at its own rate (48 kHz before 44.1).

- **Linux:** two blocks of 512 frames are queued, and the callback's thread is a realtime one (`SCHED_RR` 10). Where the
  system gives no realtime priority (`ulimit -r` under 10) the blocks are 1024. The callback raises its own thread, since
  PipeWire's ALSA plugin sets the one that opens the stream back. Raising its nice level instead did not stop the dropouts.
- **macOS, Windows:** the device's own block (not run there; it type-checks for Windows).
- **Delay**, from a command to the sink's monitor (PipeWire 1.6, a null sink, 35 clicks each): 37 ms (32-43), 73 with
  1024. cpal 0.15's default, until now: 122 (101-142), in blocks of 43 ms.
- **Dropouts:** none in 15 s with 4, 10 and 20 busy loops on the stream's two cores, nor in a Playground drive with 24 on
  its eight. The drive's mix takes 5 % of a core.
- **cpal 0.18 or newer is needed for short blocks:** 0.15 never recovers when its thread wakes after the queue ran dry; it
  repeats `POLLERR` and stays silent.
- The log says the rate and the block (`audio: 48000 Hz, 512 frames a block`) and counts dropouts (at the 1st, 2nd, 4th, ...).

## Places (ours, 2026-12-27; always on since 2026-12-28; discussion #23)

Always on; the player only says what they listen on (user, 2026-12-28): speakers (the default) or headphones, on the launcher's
Sound page and the pause menu's (`spatial_sound`, `viewer --spatial speakers|headphones`; `rbr-sound --spatial` too). Speakers is
the default because it is right on headphones as well, only flatter, while the head's filters on speakers colour the sound: the
player's own head filters it again. `rbr-sound --retail` has none, all at the car's side as in 1.02. A replay plays with the
listener's choice, not the drive's. Not judged by ear.

- `places.rs`: twelve places on the car (engine, gearbox, exhaust, four wheels, rear axle, floor, the last hit, roof, windscreen), fixed in
  its frame, given to the mixer as offsets from the camera each step. The hit is `CarDamage.at`, held to the body.
- They are the car's own (2026-12-28; before, every car had a front engine): the wheels from the first step with all four down, the engine
  and the exhaust from the model's `.ini` (`[Point_engine]`, `[Point_exhaust1]`). An engine behind the centre of mass takes the gearbox
  with it. The 037's is 0.98 m behind it, the Sierra's 1.40 m ahead. Of 102 RSF cars and our seven, three have a front engine's point left in
  a car with its engine behind (Stratos, Exige, 911 GT3 2010): under 46 % of the weight in front the point is not believed (such cars
  have 38 to 45 %, the others 47 to 65).
- A tyre block's position is where the wheel meets the road, 0.43 to 0.49 m under the centre of mass, in NGP's and in the physical car's. The
  physical car's was the hub, from the wrong origin (over a metre too far ahead) until 2026-12-28 (`the_sound_has_the_wheels_where_they_stand`).
- An engine ahead can still seem behind on headphones: the head's filters part ahead from behind by 1.3 dB at most up to 2 kHz, where the engine
  is, and by 3 to 4 dB only from 4 kHz up. `make-hrtf.py`'s pairs of directions pushed apart (7 to 8 dB there) are a trial, not in.
- `mixer/stage.rs`: a mono bus a place. `speakers`: left and right by its side. `headphones`: a dummy head's filters for its
  direction (SADIE II, `CREDITS.md`), 128 taps, the nearest of 1195 directions (2 degrees off at the median), over within a block.
  Ear delay and level at the side as measured there (0.81 ms, 15.8 dB).
- Still as before, at a side or in the middle: speech and the crew, wind, cabin sounds, reflections, verge, siren, helicopter, birds, crowd.
- Distance gains are unchanged; only the direction is new. From the driver's seat the mix's level moves by 0.4 dB at most.
- Cost: the mixer from 32-33 to 55-56 ms a second of audio for headphones (2 % of a core), 1-2 ms for speakers.
- Height needs treble, over about 4 kHz. Stones and body hits have it (a roof hit comes out 9 dB brighter than a floor hit); the gravel
  roll has next to none (4-12 kHz 50 dB under 0.3-2 kHz, still 38 dB without the cabin filter), so it is heard left or right, not below.
- A pause fades out and back in over 30 ms in the device's callback (`device::Door`); the stream stays open. Stopped dead it clicked.
- Changed on the pause menu's Sound page it goes silent for 0.07 s first (`Audition::turn`): changed at once, the two mixes
  do not meet and it clicks (a step of 0.59 of full scale; 0.02 now, as without a change).
- To hear it: `rbr-sound --camera driver --spatial headphones`, and the example `places` (each place in turn, all three mixes).
- What 1.02 has: DirectSound 3D positions, and with `UseEAX` one fixed EAX reverb on top. Height in the videos comes from OpenAL
  Soft's head filters.

## Volumes (ours, 2026-12-28)

Seven levers by what one tells apart by ear (user decision 2026-12-28), in place of 1.02's four options: overall, co-driver, engine,
gears, road, knocks and crashes, surroundings. `volumes.rs` has them and says which voice is on which; an extra's is in its
row. 1 (100 %) is our balance. The launcher's Sound page and the pause menu's (`hud::sound_page`) set them in percent, 0 to 200,
kept as `[launcher] volume`, `codriver_volume`, `engine_volume`, `gears_volume`, `road_volume`, `knocks_volume` and
`surroundings_volume`; a file without `road_volume` is from before and its four are carried over (`Settings`). A replay plays at
the listener's.

- The co-driver's 100 % is 1.6 times the pack's own level (`CODRIVER`; the user's setting by ear was 1.61 on the old scale), and
  the rest of the mix steps back 2.5 dB while the co-driver speaks (`mixer::DIP`). The countdown and the damage calls too.
- An FMOD bank's whole sound is on the engine's lever, gears and turbo in it too: its events are one car's recording.
  A bank with a `transmission` event has its own whine, so ours is off there (`FmodCar::mute`, as NGP turns 1.02's down). Its `wheel` event is brake squeal in the
  Fiesta Rally2's, over 14 % of a drive at -25 dBFS at most.
- Each lever takes away its own part alone: off, the mix loses (Lancia 037 on tarmac, Fiesta Rally2 on gravel) 5.1 and 0.6 dB with
  the engine, 1.3 and 2.8 with the road, under 0.1 with the gears, the knocks or the dry day's surroundings, which are
  heard by their tones and peaks.
- While the Sound page is open the drive's last 8 s play over and over (`audition.rs`, `Player::audition`): the mixer takes the
  steps' commands again at the volumes now, with a call put in when the co-driver said none, and the drive's own mixer
  waits beside it, so the drive goes on byte for byte as after a pause (test).

## Rally cabin (ours, 2026-12-27)

The car's sound, always on in the game (user decision 2026-12-28). `rbr-sound --retail` and `Models::cabin` off play the car as 1.02's
samples do, to compare them.

What it is measured against: 73 onboards (gravel, tarmac, snow; Rally1 to historics; cabin, helmet and broadcast microphones), kept
and measured in `~/rerbr-dev/references/onboards` (`corpus.tsv`; `scan.py`, `compare.py`, `orders.py`, `stones.py`, `bangs.py`, `shifts.py`), never shipped.
Their co-driver's words are left out of the numbers. A camera levels its own gain and rolls off over 8 kHz, so levels over time and
the top octave are not copied.

| On tarmac, median of 25 cabins (quartiles) | Real | Before | Now |
| --- | --- | --- | --- |
| Standing tone at 500 Hz, 1 kHz, share of the octave | 46 % (37-55), 24 % (15-35) | 15 %, 6 % | 52 %, 31 % |
| Noise under the engine's lines on load at 250, 500, 1k, 2k, 4k Hz, dB under the whole | -17 -18 -18 -23 -29 | -10 -9 -10 -16 -22 | -18 -16 -17 -22 -28 |
| 4.5-9 kHz, dB under the whole | -31 (-39 to -26) | -23 | -30 |

The "before" and "now" are the 037 on Luceram. What was wrong: our engine loops were fitted to whole onboards, so they hold those
cars' road and wind too; the tyre loops added it again, as loud as the engine from 400 to 1600 Hz; a squeal at 1.8 kHz never stopped.

- `cabin/engine.rs`: each of our loops (a car's `Engine/`, the default banks; not an imported FMOD bank) is split into what repeats
  every engine cycle and the rest, and each octave of the two brought to its level in 15 cabins, on and off load. Upper harmonics the
  loop lacks come from its own firing pulses, sharpened and made even, so they stand on the firing's multiples (on every half order
  each line was too weak to hear); from 1414 Hz up in half octaves. Done as the car loads, under 1 s; the files are not touched.
- `mixer/cabin.rs`: synthesised from the step. Gears: tones at the teeth that meet a second, with the shaft's sideband, by load;
  their lines are 18 to 25 dB under the whole where they show, real cars' 12 to 37, most near 21, at 300 to 2200 Hz (`mesh.py`). Found
  without the log, as in a recording, one shows in 4 of 9 drives; in 14 of 26 real cabins. Road and air: noise in four bands by ground, speed and slide. Stones: single hits at random, by speed, slide and loose ground, few big ones
  among many small (ten times rarer for 10 dB louder; a clear gravel cabin has 7 to 20 a second 6 dB over its floor, ours 8 to 10),
  each a click and noise that dies in 5 to 22 ms. No two alike: each band's level and place change from hit to hit
  (`Metal::varied`; in 13 gravel cabins neighbouring octaves step by 5 to 8 dB more or less from one hit to the next, ours 3 to 7 now,
  `tint.py`), and each band of the road has patches of its own. One wander for all of them made the octaves swell together (1 and 2 kHz alike at
  0.6 on gravel, 50 cabins 0.2 to 0.3; now 0.43 to 0.57, the 205's rest is its anti-lag; `beats.py`). Body: a strut's jolts on five modes from 41 to 176 Hz, and a big one also knocks
  from 400 to 800 Hz: 17 gravel cabins have 1 to 3.7 knocks a second, the biggest loudest at 500 Hz to 1 kHz (their cameras lose what
  is under 120 Hz, so the low modes are not measured). Our struts jump by 0.5 m/s in 20 ms 1.3 to 2.4 times a second on gravel.
- No two cylinders alike (`CYLINDERS`, `EARLY`): the loop's tone is split into what every firing shares and what differs by cylinder, and from 354 Hz
  up the second is brought to 6 dB under the first, from the loop as far as it goes, then from pulses of each cylinder's own strength and delay.
  In 28 cabins without a voice the half orders hold -6.1 and -5.5 dB of the octaves at 500 Hz and 1 kHz, ours held -8.3 and -6.7 (nearly all of it
  noise), now -6.4 and -5.3 (`parts.py`). By strength alone the engine throbbed at 30 to 100 Hz more than any recording. How many firings a cycle has is what
  most of a car's loops say: at idle the second harmonic is the stronger.
- Measuring: `measure.track` from 2500 rpm locks to half an engine's speed more often than not (our renders' logs show it); `rpm.py` is right 93 to 98 %
  of the time. Noise between the lines and levels do not depend on it, shares by order do.
- The engine idles while the camera goes round the car before the countdown (`Models::step` `sent`). NGP's sound program gets no data there and
  stops every event after 0.2 s, so the car stood silent till the count; `--retail` still does. Idle against drive: 21 to 23 dB(A) under, real 10 to 26.
- `cabin/idle.rs`: an idling engine hunts by 1 % (standard deviation) at about 0.5 Hz, only in what our loops play. Seven real waits: 0.8 to
  1.1 % in the Golf, M3 and 208, 2.6 to 3.5 % in four others (`hunt.py`); our engine model idles to the digit. A start's level under the drive was
  right already (205 22 dB; real ones 15 to 23, `starts.py`).
- A gravel road rumbles (`LOOSE`'s two low bands, up 11 dB on 2026-12-28): split by the crank's angle finely enough to part the engine's lines
  from what lies between (`parts.py`), 250 Hz was nearly pure engine on gravel (between the lines -10 dB of the octave; eight gravel cabins
  -2 to -10, median -5) while tarmac already agreed. Now -15 -12 -12 dB of the whole at 250 Hz on the throttle and -13 -9 -10 off it
  (real -13.5, -10.5), at 125 Hz -17 -14 -14 (real -12.5). Snow's 250 Hz band went up 9 dB the same way (-16 -13 on, -15 -12 off; real -14, -11.5). Voices sit in these octaves: only clips without one count.
  That band's skirt was then the loudest thing in the car up to 4 kHz, so gravel has a band of its own, cut off at 300 Hz (`cabin.rs` `GRAVEL`,
  2026-12-29). Eight gravel drives of four cars had -9 -11 -14 dB of the whole at 1, 2, 4 kHz, now -13 -15 -20; eight gravel cabins -14 -17 -23 (medians). The
  noise between the engine's lines at 1 kHz: -9.5, now -14.5 (real -14.7). A steady hiss hid the stones: 2 to 3 stood out a second, now 8 (real 6 to 12, `stones.py`),
  and the octaves over 2 kHz flutter as the clips' do. Gravel is 1.5 LU quieter, tarmac and snow as they were.
- Loose ground flies at the tread's speed, not the car's (`cabin.rs` `tread`, 2026-12-29). Wheels spin at 11 to 18 m/s for 1.5 s off a gravel line, and threw no
  stones: 2 and 4 kHz stood 5 and 7 dB under the drive's level 5 to 13 s on, in seven clear launches at 0 and +2 (some of it a camera's gain, up after the quiet wait).
  Now 4 and 6 under in the first 0.8 s, 2 and 3 in the next (4 and 5 before).
- Snow: a ground whose first material is snow is all snow here. 1.02's table has its Arctic road at an eighth of snow and the rest gravel
  (its loops' blend), which threw a gravel road's stones on it. On two Arctic drives of the autopilot (205, Sierra) the noise under the
  engine is -14 -12 -13 -16 -22 dB at 250 Hz to 4 kHz, in 11 snow clips -13 -11 -11 -15 -21. Ice hits at 0.3 of the stones' rate: the clips
  have 8.7 hits a second at the median, tarmac 5.7, gravel 9.9.
  A slide raises it by gravel's rule (`SCRUB`): the loudest 3 % of the 1.4 to 5.6 kHz noise stand 4.9 dB over the middle in the 11 clips, 4.4 on our
  Fabia's drive (gravel clips 7.7). No clip says when the car slid.
- Studs (`mixer/studs.rs`, `tyre::ground`; the car state's `Tyre::studded`, tyre 6 on either physics): about 190 taps a metre a tyre on tarmac and ice,
  apart at a walk, a rush at speed; in snow and gravel they sink in. One clip of a slow studded car has its taps as loud in every octave from 500 Hz to
  8 kHz. Two studded rally cabins on winter tarmac (Monte 2015, Jänner) have 3.9 4.6 6.7 4.9 dB more noise at 500 Hz to 4 kHz than the tarmac clips;
  ours on Joux Verte over 58 km/h 1.0 1.9 4.9 5.6. Guesses: how loud from outside, ice at half of tarmac, how each tap grows with the speed.
  Clips in `~/rerbr-dev/references/studs`.
- Tarmac has no loose stone, whatever its name (2026-12-28). 1.02's table mixes its gravel loop into every tarmac but the clean fine and coarse
  ones (`Medium_Clean` 37.5 %, `Fine_Covered` 50 %) for a coarser roll, and stages lay those over whole clean roads for their grip (Peyregrosse,
  Duesaigues, Mulholland 65; Mont Ventoux, Joux Verte 45; Cauterets, Erken 53; Bareyo 81): the cabin threw stones and a gravel road's
  noise there. The 037 on Peyregrosse now: -2.4 -5.2 -4.4 dB at 2, 4, 8 kHz, under 1.5 dB below. The tarmac levels stand, fitted on Luceram (all 37).
- These stand for 1.02's whine, tyre loops, rumble, wheel stones and wind, which `cabin::mute` turns off; the squeal stays at a tenth,
  the turbo's whistle and blow-off at a third (6 turbo cabins have a thin line over 4 kHz at most and no flutter on a lift, only
  bangs 60 to 130 ms apart). The blow-off and the dog rings come through a 900 Hz low-pass.
- The exhaust's pops and bangs and the gear changes are hits of the same kind as a stone's (`mixer/cabin.rs` `EXHAUST`, `CASING`),
  when and as loud as the models ask. A bang in four cabins with clear ones is loudest at 500 Hz, 8 to 11 dB less at 250 Hz, 12 to
  15 at 2 kHz, over in 28 to 42 ms; the samples were loudest from 125 to 500 Hz and over in 6 to 14 ms, ours now 0, -8 to -11, -11 to
  -14 dB and 24 to 44 ms. An upshift (9 clips, 4 to 26 shifts each) is a dip of 3 to 7 dB from 500 Hz to 1 kHz for 0.2 s with small knocks.
- The body takes a step's push over the step's 7 ms: all at once it buzzed at 143 Hz and every multiple of it.
- Fixed resonances do not work here: stones on 32 fixed modes, and a room of four short delay lines, both left standing whistles at 2 to
  6 kHz that no recording has.
- The engine and what is synthesised are raised by 1.5 dB (`cabin::RAISED`), as four drives came out 1.0 to 2.2 LU under the game's sound.
- Off the throttle our loops are raised 3 dB more (`cabin/engine.rs` `OVERRUN`, not the idle): 24 clips lose 0.5 dB in the 0.3 s after the
  driver lifts to brake (`lifts.py`, only where the engine's lines are clear), our four drives lost 3, now 1. Not all the way, as a camera that
  levels its gain may hide some of it. The four are now 0 to 0.5 LU under the game's sound.
- The limiter (`mixer/cuts.rs`): our engine model drops single firings over the last 200 rpm (`rbr_engine::ecu::LIMITER_RANGE`) and at
  0.6 of the limit on a turbo car's launch, while the loops held a steady note (the Sierra's start: 3 s of it). The same share of
  firings is now taken out of our loops (at most 0.75), by the rule, not the model's own count; another's bank has its own limiter.
  No recording holds a limiter long enough to measure (11 cabins).
- The roadside sends our cars' engine back (`mixer/mod.rs` `ECHO`): the reflections of "Engine" below hear 1.02's engine only, which is silent
  with a bank, so a wall did nothing to them. The same probe and taps, a wall within 5 m 11 dB under the engine and heard up to 2 kHz: beside
  Luceram's rock the echo is 12 to 17 dB under it, on Puy du Lac's open road 28 and less, on the wall's side. The level is reckoned from the
  6 m there and back; no recording tells what was beside the road.
- The road rumbles under the engine's notes, on tarmac as on gravel (`cabin.rs` `BANDS`, `RUMBLE`). A microphone only takes low notes away, so the
  clips with the most say what a cabin has (`bass.py`, `low.py`): the upper half of 30 has -15 to -5 dB of 177 Hz to 5.6 kHz at 31 Hz, -9 to
  -1 at 63 Hz, noise between the engine's lines that hardly follows the revs. Ours had -20 and -14, now -8 and -6.
- The cabin is round the driver (`mixer/around.rs`): the whole mix but the speech goes through five all-passes an ear, at notes 15 % apart, so the ears
  hear it in other phases from 500 Hz up. 13 cabins recorded in true stereo (`width.py`) have their two sides alike by 0.98 0.95 0.81 0.67 0.64
  0.61 0.55 in the octaves from 125 Hz; ours were 0.99 1.00 0.99 0.98 0.96 0.94 0.95, now 0.99 1.00 0.89 0.62 0.67 0.59 0.49. The all-passes keep
  every note's level in each ear (echoes of its own for each, tried first, leaned single bands 5 dB to a side); mono loses 3.3 dB at most at a note. Not
  with positional sound on headphones, whose head does it. A hit moves 1.1 to 1.7 dB to a side there (`moves.py`), ours 2.4 to 3.5, now 1.2 to 1.8
  (`cabin::side`). From outside the clips are all but mono, as ours.
- The cabin's echoes (`around.rs` `ECHOES`): 30 cabins' average spectra have a ripple that stays where it is through a clip (0.9 alike between its halves), 1.5 1.2
  0.8 0.6 0.3 dB at 500 Hz to 8 kHz; ours had 0.7 0.6 0.3 0.1 0.1, now 1.3 0.9 0.8 0.4 0.2. By delay it is about as strong in each half octave from 1 to 30 ms, and the
  same on both sides of a recording, so both ears get the same eleven echoes, 22 dB down each. The width stays as it was. Not on headphones with positional sound.
- Left alone: our octaves rise and fall together more than the clips' (`together.py`, 54 of 72 pairs outside their middle 70 %). A camera's automatic gain put on our
  renders takes that to 13 to 27, so it is mostly the recordings'; neither the limiter nor the loops' own balance by revs does it (both tried).
- From outside (`mixer/open.rs`): 1.02 plays the engine at full level out to 40 m and nothing of the tyres past it, so a car hardly comes
  or goes. Past 7 m (the chase camera, which keeps its level) every part of the car falls by distance^0.8, the air takes the top off
  (4 kHz at 100 m), and thrown stones land where the car was, 0.45 s later on average. In 13 spectators' clips
  (`~/rerbr-dev/references/trackside`, `passby.py`) a pass is 11 to 19 dB down 2 s before and after it, 14 to 21 at 3 s; the trackside
  camera on four drives had 0 to 6 passes in 70 s that rise 5 dB, now 11 or 12, 8 to 13 dB down at 2 s.
  Its filters start at the sound's own first sample: from nothing, a cut to an outside camera ticked 8 to 15 dB over an idling engine.
- Outside the engine gets its top back (`Open::bare`), as the loops are brought to a cabin's: in ten spectators' clips (`tone.py`) a passing
  car has -15 -18 -25 dB of the whole at 2, 4, 8 kHz, ours had -16 -22 -28, now -15 -19 -24; 250 Hz to 1 kHz agree within 2 dB.
- Outside the engine's notes stand out of the noise (`engine::clear_outside`): in seven clips (`exhaust.py`, 74 passes) what lies between
  them is -12 -12 -13 -17 -18 -20 dB of the whole in the bands from 177 354 707 1414 2000 2828 Hz; ours had -11 -9 -9 -16 -18 -21, now -12 -11 -12
  -18 -19 -21: the `ext` loops keep less of their recording's noise from 177 Hz to 4 kHz. The notes' own levels fitted,
  and outside the cylinders hardly differ, in the clips and in ours. The thin lines round 4 kHz of three clips are a Rally2's gears (two) and
  a horn: nothing of the engine's is missing there.
- The road from outside is our own noise too (`open.rs` `TARMAC`, `LOOSE`, `SNOW`); the tyres' loops, ours and 1.02's, are heard with `--retail` alone, but for a tenth of
  the squeal (`cabin::mute_tyres`). They put a rumble under the car that no recorded pass has. What lies between the engine's notes, dB of the whole in the bands from 177 354
  707 1414 2000 2828 4000 5657 Hz (`exhaust.py`, medians):

  | ground | real | with the loops | now |
  | --- | --- | --- | --- |
  | gravel (5 clips, our 11 drives) | -12 -12 -13 -17 -18 -20 -23 -28 | -10 -9 -11 -16 -17 -19 -20 -24 | -13 -11 -11 -15 -16 -18 -19 -23 |
  | tarmac (4, 3) | -15 -14 -11 -16 -19 -23 -23 -27 | -9 -7 -9 -13 -16 -20 -19 -25 | -15 -11 -10 -12 -15 -19 -17 -23 |
  | snow (9, 3) | -16 -11 -12 -17 -18 -22 -23 -27 | -11 -10 -12 -19 -17 -19 -23 -26 | -14 -11 -12 -18 -16 -18 -22 -27 |

  What is still too much over 1.4 kHz is the engine's: tarmac has it with no tyre at all. So tarmac's own level is a guess, 5 dB under studs. The stones land 4 dB quieter
  than before (they alone made about -21 dB at 4 and at 8 kHz on gravel); ice falls into the snow without a sound. Measure our passes from 12 s on: the spoken countdown reads as one.
- Room (2026-12-28; user: it sounds like a microphone at its limit). It was ours, not the recordings': the mixer's limiter held three
  Theux drives down by over 1 dB 33 to 42 % of the time and ducked by over 3 dB 30 to 45 times a minute, half back after 65 ms, which is what a
  camera does. Now 1 to 2 % and 0 to 3 times, back after 10 ms, at 1.5 to 2 LU less. Four causes: a stone's bands varied by up to
  11.6 dB over its size (`struck.rs` `LOUDEST` holds the whole hit: the mix's highest peak went from 10 to 12 dB over full scale to 5 to 7;
  the loudest hundredth of the hits is 11 to 20 dB over the floor, in 30 gravel cabins 12 to 16.5); a slide raised the road without end (`SCRUB_MOST`, 6 dB); one slow release for a single hit and a loud
  while (`limiter.rs` `RELEASE`); and no room at all (`mixer::ROOM`, 3 dB).
- Cost: the mixer from 12-16 to 23-28 ms a second of audio. With positional sound the wheels and gears play from their places.

## Faithful and ours

Every source is faithful except the divergences documented as ours in each module (`mixer/mod.rs` lists the mixer's;
`engine.rs`, `car.rs`, `tyre.rs`, `impact.rs`, `menu.rs` their own). Decisions kept here:

- Frame clock, resampling, stereo balance, fades, pitch/gain variation, cabin low-pass: `mixer`.
- Realism (rally car): hotter in-car engine EQ, dog-box whine with coast whine, anti-lag crackle, sound limit 32.
- Engine grains, whine smoothing, blow-off once per arming, software tyre path, gear-click edge, wipers per blade
  change, impact spacing, hard reflections, late-join countdown skip, retail fallbacks, own bird timer, siren at the
  sphere: the source's module. H-shifter grind: `grind.rs`.
- No music (user decision).
- Limits of 1.02 lifted (user decision 2026-11-04): the engine follows the rpm to 20 000 (`engine::RPM_CEILING`; 1.02
  clamps at 9000, 0x731cd4), above the top bank only the firing period shortens; the co-driver speech queue is
  unbounded (`SpInsert` 0x4dd4d0 holds 10); Doppler on the car heard from outside, the siren and the helicopter
  (`world::doppler`, 343 m/s, the camera's velocity from its motion, the car's factor smoothed over 50 ms; inside the
  car exactly 1; the helicopter is taken at rest).
- The window hears from the frame's camera (2026-11-25): its scene is set, and the drive's and the scripted events'
  sounds played, after the camera follows the car, as the video export does; before, a cut was heard a frame late.
- Wind and birds (1.02: a replay's, `Scene.replay`, wind outside the car, birds with the car over 50 m away): a replay
  and the video export set `replay`; while driving they play from every camera outside the car (birds without the
  50 m rule); the birds never from the in-car views.
- In-car wind while driving (`world::cabin_wind`; 1.02's `Vf08` 0x4aaf50 in-car branch, unreached in a race:
  `a = |v| * 0.1`, gain `Wind amp * clamp(a, 0.1, 1)`, pitch `a * 0.25`): 1.02's pitch; the gain ours, 0 to 10 km/h,
  linear to twice the `Wind` amp at 160 km/h (1.02's is full from 36 km/h), through the cabin low-pass; an FMOD bank
  with `event:/wind` mutes it as before. Speed ramp at full throttle (Corolla, scratch render): wind 21 dB under the
  engine at 60 km/h, 14 at 100, 11-13 from 150 (1.02's gain: 16 from 36 km/h; not in code).

## Engine

Mechanics in `engine.rs` (inputs, bank, slew, crossfade, grains, `MixScale`, output filter), reflections in
`reflections.rs`, whine/turbo/blow-off in `car.rs`.

- Gear and diff whine (`car.rs`; levels are game feel): at 1.02's level, or half that when the spec says `gear_engagement: synchro`
  (6 dB down). Until 2026-12-26 a dog box's was 1.8 times it, level with our cars' engines in the car (-21 to -23 dBA); an RSF bank's own
  transmission lies 6 to 16 dB under its engine. Now 4 to 5 dB under. The physical car's pinion teeth come from pairs of 49 (`physical::rest::pinion_teeth`; the
  median of 118 NGP packs). The nearest fraction to each ratio alone jumped between gears: the A110's whine went from 630 Hz in
  3rd to 1313 Hz in 4th, 7 dB over the engine there; now 973 and 1050 Hz, 6 and 3 dB under it (a replay, in the car).
- The final drive's teeth are its crown wheel's: they go with the driven wheels' spin (`+0x9d4`, the final drive's row's
  gear; 1.02's 9 to 35). Until 2026-12-28 the physical car sent the pinion's 8 or 9, so every car's final drive whined four to five times too
  low, at 80 to 150 Hz. The level is as it was (0.1 LU).
- All 8 cars use `subaru.eng`; four of the other `.eng` files cannot load in 1.02 (not in code).
- Output is `E30Engine::Vf08` (0x4cebc0; in-car filter at 0x4ced95, `mixer::INSIDE_CUTOFF`): in the car the 400 Hz low-pass at gain 2 (`InsideCutFrequency` is not read); outside the dry block plus its low-passed self above 2500 rpm.
- Roadside reflections (ours, realism; tuning is game feel): with a stage loaded the two reflection taps follow the
  roadside instead of 1.02's fixed 1.6/1.4 m (`rbr_render::roadside` probes it after each frame's step, `Scene.roadside`
  carries it, `reflections::side_gain`/`side_cutoff`/`side_delay` map it; `viewer --no-roadside` and a missing probe
  keep 1.02's). Probe: the `.trk` scenery placements by their boxes' footprints (surface id sets the hardness; bushes,
  `Bendable_Tree`, spectators and cones left out; the index keeps the first two for the verge) summed in a 120° lobe
  each side to 35 m, plus 4 `.col` rays a side (square of the face's cosine, so the road and gentle slopes count for
  nothing) and a ceiling segment. Delay is the round trip, gain `4.5 * size * hardness * min(1, 5 / d)` capped at 2,
  cutoff 1.2-6 kHz by hardness halved by 40 m, under 750 Hz in the car; glides 30 ms (delay, slew 0.16 sample/sample)
  and 25 ms (gain), a jump over 1.5 m of path crossfades in 20 ms. Outside cameras: the same from the car, sides as the
  camera faces.
- Placements by their footprints (ours, 2026-12-29, user: missing echoes; not judged by ear yet): `Post::nearest` gives
  a placement's distance and side, its line and thickness its cross-section, in place of the cylinder round it, which
  put a long wall beside the road at the car (skipped) or metres too near. Along the drivelines of 242 stages the car
  is inside a cylinder on over 1 % of the line on five (479, 480, 506, 511, 567); there placements over 1.5 m lie 0.1
  to 0.4 m from their meshes at the median and 0.3 to 2.8 at the 90th percentile (the cylinder 0.8 to 2.6 and 6 to
  17). In-car mean side gain on the retail stages -0.7 to +0.1 dB, so `ECHO_GAIN` stays; on the walled modded stages it
  moves by over 0.3 on 5 to 21 % of the line (346 most). 75 s of the user's drive on 519, in the car: the mix moves
  -0.6 to +0.4 dB in any half second, the same peak. A slab holds the car on 3 % of 479 and 480: no echo of it there.
- Roadside evidence (scratch, not in code): probe 7-11 us mean, 13-23 us p99, under 0.1 ms worst a call over 32 000
  poses (retail, release). Along the retail drivelines at 22 m/s the in-car mean side gain is about 0.9 on forest stages
  (35_N, 22_N, 4x up to 1.2 on Mont Blanc's walls), 0.1 on 66_E (80 % open) and 0.4-0.8 elsewhere, against 1.02's 1;
  every retail stage but map 69 has scenery.

- 1.02's engine payload's turbo words (`Sim7D30` 0x517d30): `p[2]` the shaft speed (rad/s), `p[3]` the charge
  over the air, `p[6]` the blow-off flow `(charge - air) * lift * 0.05` and `p[7]` the blow-off valve's lift (state
  `+0x48`, up to def `+0x68` `TurboBlowOffCoefficient_NGP`, from def `+0x48`/`+0x58` the min/max blow-off pressures;
  NGP keys at `+0x3c`/`+0x4c`/`+0x5c`, values `+0xc` on). Nothing reads `p[7]`; rbr-recomp names it the wastegate,
  but the wastegate is def `+0x78`-`+0x98` and does not reach the payload.
- The physical car's come from its engine model's telemetry (`physical/state.rs`): the shaft speed times 0.78 (the
  1.02 sim's over the model's, 0.79 at the median and 0.78 at the 99th percentile, Fiesta Rally2 on track-11_O, 90 s of autopilot, both
  read from the same run), the boost over the air (the two already agree: medians 1.54 and 1.62), the blow-off flow by the 1.02
  formula on the valve's opening times 1e-4 (the Fiesta Rally2's lift with the valve open), and whether its anti-lag runs. Same
  drive, 90 s: blow-offs 16 against 7 from the 1.02 sim.
- Anti-lag under the model (ours, realism, 2026-11-07; `exhaust::AntiLag`, `fmod::FmodCar::model_pop`): one source of
  pops. From its first run on, the crackle plays one burst of 0.3-0.7 s (`BURST`) each time
  the model's anti-lag starts, and only then (a lift no longer fires it), 0.1-0.35 s apart (`GAP`), at the
  misfire pops' gain (`ALS_GAIN` 1, 1.6 since 2026-12-07; user 2026-11-07: the real rate and level, 0.04-0.25 s for as long as anti-lag
  ran at 2.5 times, were too much to listen to); the
  anti-lag is no misfire (no 1.02 pop, bang or run from it) and ends a misfire's pop run; an FMOD bank's backfire plays
  each of those pops (`exhaustpop` 0.95 on its step, 0 between). A bank whose backfire event has no instruments
  leaves those pops unmuted on the 1.02 voices (user decision 2026-11-07; NGP's mute stands for everything else),
  unless its off-throttle engine recordings crackle of their own (`fmod::CRACKLE_SPREAD`: 5 ms level at p95 over
  the median above 6 dB): of the 57 RSF banks, 48 have an empty backfire event; Focus Mk II WRC, i20 WRC 2021,
  Impreza WRC S9, Escort Cosworth, 208 Rally4 and BMW M1 crackle (6.2-21 dB, bursts of 4-9 peaks/s 9 dB over the
  recording's median), the Fiesta Rally2's overrun loops are steady (2.8-4.5 dB, 0-1.5 peaks/s), as are the Fiesta
  R5's (the same recordings), Fabia R5's and 208 R2's. Before the first word (the run's first lift) and on cars
  without anti-lag (turbo cars only since 2026-12-07) the crackle still fires on lifts (on a bank that mutes it, unheard). NGP's sound is byte-identical (rbr-sound render of an NGP
  drive). Cars without anti-lag under the model: byte-identical (Golf II GTI 16V).
- Real anti-lag (evidence for `GAP`, `ALS_GAIN`; onsets of 2-8 kHz energy in 5 ms frames 9 dB (roadside) or
  5 dB (on board) over the median of the 0.5 s around, grouped into bursts at gaps under 0.4 s; not in code): a VW
  Polo GTI R5 from the roadside (youtube.com/watch?v=Uv0AmwP-gSA, 523 s) gives 36 bursts of 7.3 bangs/s median (5.8
  to 9.6 at p25-p75), 0.48 s long median (1.39 max), the bangs 11 dB over the median (16 at p90); a Hyundai i20
  Rally2 helmet camera on a stage (youtube.com/watch?v=azDl6hZIk3g, 176 s) 30 bursts of 5.8/s (4.5 to 6.9), 0.55 s
  (1.49 max), 5.9 dB over. Gaps within bursts: p10 0.045 s, median 0.095 (roadside) and 0.165 s (on board), p90
  0.31-0.34 s. Published ALS guides (MoTeC, Link, rallycars.com, Wikipedia) give no pop rate or level. Whether the
  rate follows rpm, and how long bangs last on a lift longer than the videos' (about 1.5 s), is not known.
- Anti-lag, Fiesta Rally2 under the model, autopilot on track-11_O (90 s; `rbr-sound --log` counts): with its FMOD
  bank nothing was heard before (its backfire events are empty, so NGP's mute took every 1.02 pop); now its pops in
  bursts of 5.8-7.2/s at 76-88 s, 6.7-8.8 dB over the 2-8 kHz median in the car, 6.7-9.4 dB in the chase view. On
  the 1.02 voices (`--no-fmod`, inside) the lift at 56-66 s went from 7.4 pop steps/s (bursts of 39-66/s, 2.9 bangs/s)
  to 2.3/s, the stage at 76-88 s from 15.5/s (bursts of 14-33/s, 9.8 bangs/s) to 3.2/s (bursts of 5.9-8.0/s, 0.2
  bangs/s); 6.7-8.5 dB over in the car, 9.6-9.8 dB in the chase view (p90 15.7). Focus Mk II RS WRC 2006 (backfire on
  its `_ext` event), chase: its backfires in bursts of 6.8-9.9/s. NGP drive (FMOD and 1.02 voices) and the Golf II GTI
  16V under the model: byte-identical renders. Renders `/tmp/als-sound-renders/` (not kept).
- The lift's crackle (ours, 2026-12-07, branch `sound/lift-crackle`; user: too much crackling, not realistic, the
  cracks not loud enough): a lift fired 0.35-0.9 s of pops 0.03-0.12 s apart at 0.45 of the misfire pops' gain on
  every car, turbo or not. Now only a car whose turbo turns (`engine[2]` above 0) crackles on a lift, with the
  model's burst (`BURST`, `GAP`), and every anti-lag pop plays at 1.6 (`ALS_GAIN`, +4 dB on November's 1). The
  user's drives, in the car (`rbr-sound --replay --log`): Fiat 131 Abarth (no turbo, 400 s) 1125 pops, exhaust pops
  and bangs to 346, all from the misfire word (197 steps of it); Fiesta WRC 2014 under the engine model (136 s) 109
  as before, its 81 anti-lag pops at 0.8 for 0.5. Not judged by ear.
- Open: other cars' blow-off valves take the Fiesta Rally2's lift; on banks with a backfire event and crackling
  overrun loops (Focus Mk II WRC outside) the model's backfires play beside the loops' own crackle.

## Exhaust and car effects

Mechanics in `exhaust.rs` (pops, bangs, runs, engine fire, anti-lag) and `effects.rs` (ignition, dog rings, cooler,
wipers).

- Only the wipers fire in the drives tried (check coverage, not in code).
- Wipers from the glass (ours, realism, 2026-11-05; `effects::Glass`, `rbr_render::sound::glass`,
  `Player::set_glass`): with the renderer's glass model the wipers play as its blades move, in the car only, instead of
  1.02's 0.4 s timer under precipitation (kept without a glass: `rbr-sound`, a car without a windscreen chart). The
  motor loops while the blades are off the park; each stroke the glass begins (`Glass::stroke_count`) plays one stroke,
  wet by the water under the sweep (the film's mean over the swept cells plus the share the water, snow and trails
  cover; fully wet from 0.08) and dry for the rest, by equal power, so the mud-driven auto wipers on dry glass scrape.
  A slap for each puddle splat the glass landed (2026-11-05) was removed 2026-12-13 (labelled bad, 1.02 has none).
  Recordings embedded (`data::GlassBank`, `sounds/CREDITS.md`): in-car wipers (strokes and the motor from between them)
  and a dry-glass scrape; the retail `CAR::WIPER` samples stay for 1.02's path. Levels:
  the motor 0.5 of the `WiperEngine` amp, a stroke 1.6 of the `Wiper` amp (the recordings' loudest 50 ms at -15 and
  -18 dBFS). Autopilot on wet 52O, GC8, in the car (`/tmp/wipers-rain/`, not kept): with no rain and the wipers on
  continuous each stroke scrapes about -29 dBFS (20 ms), as loud as the whole mix at idle and 15 dB under it at speed.

## Tyres and surfaces

Mechanics in `tyre.rs` (loops, rumble, gravel hits, rattles, software path, low-pass; the exe's surface table from
`rbr_formats::exe_data`); NGP's road list built in (`rbr_formats::world_tables::ROAD_SURFACES`, 2026-12-24: read from
the player's NGP.dll, a retail install without it had no sound and a disc-less one rattled on every road).

- In the car the road noise already follows speed and surface: the level's speed term `min(speed * 0.05 + slip *
  0.1, 1)` (full by 72 km/h) on the surface's own loops (gravel, tarmac, snow; table pitch, cabin low-pass), and the
  rumble off tarmac (full by 36 km/h, pitch 0.8-1.2) (`tyre.rs`; checked 2026-11-05).
- Ours (game feel, `tyre::roll_pitch`): in the car the rolling surface loops (not the skid loops) rise in pitch from
  the table's at 72 km/h (wheel speed) linearly to +20 % at 180 km/h, held above; level, rumble, stones and outside
  cameras unchanged. Speed ramp (tyre layer alone, gravel and tarmac): commanded gain identical, output level -0.2 to
  -0.3 dB from 140 km/h (the cabin low-pass), spectral centroid 717 to 823-853 Hz (scratch render, not in code).
- Water (ours, 2026-11-05, `tyre::Water`): 1.02's splash is 0 in every drive tried, so the renderer's water per
  wheel plays instead (`wheel_spray::water`, the spray's own: puddles with `--enhance wet`, the wet tarmac film, the
  water surface; `rbr_render::sound::water`, `Player::set_water`; without it, 1.02's splash alone). The retail data
  has one water sample, `Surfaces/Normal/water.wav` (NormalWater and SkidWater, a steady swish), and no wet surface
  loops; the wet-road loop we embedded (`WheelLoop::Hiss`, a CC0 pass) was removed 2026-12-14 (user), so a wet road
  only stops the squeal. Puddle depth is the spray's plume depth (`wheel_spray::puddle`, standing water 0.15 to
  0.6; a rut's 0.08 film is 0); wet tarmac's film (standing 0.5 under `--enhance wet` in wet weather) swishes by the
  same depth. In a puddle, the swish on `water.wav` by the depth over 2 to 15 m/s, 0.78 of the pitch off tarmac. It
  takes the tyres' distance gain (1.02's wetness: flat) and in the car the cabin low-pass.
  Three recordings of a car through water played as a splash on running into a puddle, its gush ducking the swish and
  hiss (2026-11-05); removed 2026-12-13 (labelled bad, 1.02 has none).
  Autopilot drive on wet 54O, Corolla (`/tmp/water-sound/r6/`, not kept): the wet gravel hiss 10-13 dB under the
  tyres; without water, output identical.
- Tarmac skid loop (ours, 2026-11-12, on trial): `TIRE::SURFACES SkidTarmac` is a 0.98 s loop at a constant level
  (50 ms envelope std 0.18 dB, a 1335 Hz tone, -7.9 dBFS RMS); in its place six seconds of a real car's squeal
  (embedded, CC0, `CREDITS.md`: 930-1100 Hz with its octave coming and going, envelope std 1.3 dB, -12 dBFS RMS, so
  4 dB lower). Gravel and snow keep theirs. No open recording of a low sideways scrub without a squeal on top was
  found. Stones tried and dropped the same day (user: keep the retail `IMPACT::GRUS`; pebbles on a metal box, branch
  `sound/stones`). Not judged by ear yet.
- Surface shares (ours, 2026-11-13): `M7ea0` plays a surface's two voices both at the first material's share, so a
  one-material surface doubles its loop and a mixed one loses it: snow stages run on mixed surfaces (RSF 615: 117,
  snow 0.375 and gravel 0.625, 74 % of the wheel steps; 103, snow 0.875, 23 %), gravel and tarmac stages on
  one-material ones (99 % on RSF 367 and 1654149). The snow tyre layer sat 6-7 dB under gravel's and tarmac's
  (median -24.5 against -18.5 dBFS, tyres alone, at 25-35 m/s). Ours: each voice at its own share, the mixer's
  `TYRE_TRIM` doubled, so one-material surfaces keep their level exactly and a mixed surface's two loops the same
  power: snow +7 dB (now -18), gravel and tarmac median 0.0 dB (the loops' phase moves after a mixed patch). The
  retail snow rolling loop is a low rumble (centroid 200 Hz, 72 % under 250 Hz, 4 dB under gravel's A-weighted at
  the same RMS); the open recordings of cars on snow found (Freesound CC0) are street passes with the engine on top. `tyre::SKID_FADE`, `SQUEAL_*`): 1.02 swaps a wheel's rolling
  loops for the skid loops once the grip word (`0.75 * slip phase + 0.5`, NGP's phase 1 at the friction peak, 2
  sliding) passes the threshold (1 under NGP: two thirds of the way to the peak). Ours fades the skid loops in from
  half way to the peak (0.875) to the peak (1.25). On tarmac the rolling loop plays on and the squeal's volume is the
  sliding power, normal force times (contact speed + spin slip * 0.315 m), full at 150 kW, times `(1 - wet)²` with
  the renderer's water; past the peak its pitch falls to 0.9 at a full slide. Loose rolling loops give way to their
  skid loops at 1.02's level. RSF 1654149 replay (in the car, tyres alone, `/tmp/squeal/`, not kept): past two thirds
  of the peak 13 % of the time; power while squealing median 55 kW, 90th percentile 185; loaded wheels near the peak
  +2 to +3 dB, light sliding wheels quieter, the layer +0.4 dB overall. Gravel (RSF 367) +0.2 dB median. Not
  driven by the soil flow (word 2, which follows the phase on gravel): snow's is unmeasured.
- Lancer leaving the road at 69.9 s, in the
  car: -22 to -17 dB over 200 ms now (evidence for the gain law, not in code).
- Verge (ours, 2026-11-05, `verge.rs`): 1.02 has no grass, bush or branch sounds. The renderer's `rbr_render::verge`
  gives each frame each wheel's share on grass (the tyre payload's two surfaces' `Grass_*` blend) and the bushes and
  bendable trees the body is in (`rbr_render::sound::verge`, `Player::set_verge`; without it nothing plays): the
  roadside index keeps their `.trk` placements (`Growth`, left out of the echoes), the body a 4 x 1.8 m box from 0.35 m
  below to 0.9 m above the car's centre, each placement widened by 0.5 m of foliage (the meshes are cores and trunks,
  0.1-0.4 m across). Grass loop `2 * sqrt(share / 4)` over 1.5-20 m/s, brush loop `1.4 * min(sum(density * depth /
  0.5 m), 1)` over 0.5-12 m/s, both pitched 0.8-1.2 and 0.85-1.15 to 30 m/s, falling with 150 ms; a hit on each new
  bendable tree (bush: half times its density) over 2-20 m/s, at most 2 a frame, four samples in turn (no random
  numbers, no mixer variation). Loops through the cabin low-pass, hits through the stones' 2.5 kHz shell filter (the
  cabin's 1 kHz left them 30 dB under the mix), all at the tyres' distance gain. Stones: no CC0/CC-BY recording of
  stones on an underbody or arch was clean enough (the interior and tyre-mic gravel drives carry the road's roar under
  every tick), so the retail `IMPACT::GRUS` stay. Away from the verge the output is byte-identical to main (rbr-sound
  binary and the verge path with an empty verge, 61_M autopilot, chase and cockpit); the hits count under the sound
  limit, so in a crash that saturates it they change which stones play. Probe 0.7-1.2 us mean, 1.3-3.5 us p99 a frame
  (retail, release); the echoes' probe unchanged (15.8 vs 16.0 us on 42_M). Retail roadside vegetation is sparse near
  the drivelines (42_M: 5 placements within 6 m of the autopilot's first 60 s), so most corners cut over grass alone
  (not in code).
- Branch hits removed (2026-12-14, user): the verge plays its two loops only (`Shot::Branch`, the eight branch files
  and their rows went); a bendable tree's new contact still bursts the loops full. The entries below keep the hits'
  history.
- Verge, tall vegetation only (ours, 2026-11-12, on trial; user: no sound for short grass, the patter is better
  than the swish): grass under the wheels plays nothing now (the stages mark grass by firmness, not height). The
  patter loop (`Loop::Grass`: the four stick-on-tall-grass hits laid 45 times a second into 6 s, `CREDITS.md`, in
  place of foley of a person in high grass) plays with the brush on the body's contacts with bushes and bendable
  trees (level 2 by the contacts, 1.5-20 m/s), and a wheel on a bush or bendable-tree surface counts as a contact
  (`Verge::brush`, two wheels full). In the car both loops take the stones' 2.5 kHz shell filter at 2.5 times the
  level (`mixer` `VERGE_GAIN`): through the cabin's 1 kHz filter the grass loop (85 % of its energy above 4 kHz)
  lay 21 to 29 dB under the mix. Sherwood Forest I (RSF 367, Lancer Evo II, the user's drive, in the car): six
  encounters in 10 min, 3.6 s in contact, 9 branch hits; the added sound 6 to 18 dB under the mix (one at walking
  pace silent). `rbr-sound --verge CSV` plays the contacts `rbr-render`'s `verge_probe` example finds along
  `--poses`; a replay whose stepping program is gone steps with `--standalone`. No open recording of a vehicle
  through grass or brush was found. Not judged by ear yet. Levels, speeds and the in-car filter: the next entry.
- Verge, quieter and in bursts (ours, 2026-11-15, user: the brush more realistic and lower; not judged by ear yet):
  both loops play `contacts * (0.4 + 0.6 * burst) * smoothstep(2-30 m/s)`, the patter at 2, the brush at 1. A new
  contact sets the burst to its density (a tree's 1), which falls with 100 ms to the drag along the body, so a hedge
  is heard bush by bush; the level rises to 108 km/h (the brush was full from 43 km/h, so a slow push through a
  bush was the loudest contact). Branch hits at half the gain. In the car the loops take a 1.2 kHz filter at 3.5
  times (`mixer` `VERGE_CUTOFF`, `VERGE_GAIN`), the hits the stones' filter as before. Sherwood Forest I's first
  65 s (RSF 367, Lancer Evo II, the user's replay, which differs from the drive after that) with six scripted
  contacts at 11 to 28 m/s (`--verge`; the loops alone as `--solo loops` with it less without it): in the car 13
  to 20 dB under the mix (before 5 to 13), each 5 to 11 dB lower (a dense bush at 11 m/s 11, a hedge at 21 m/s 8),
  the loudest 10 ms 4 to 14 dB under the mix (before from 2 dB over it to 7 under); 7 to 9 % of the energy above
  5 kHz (before 14 to 18 %), centroid 1.6-1.9 kHz (2.4-2.9); from the chase camera 5 to 11 dB lower. Without
  contacts the mix is byte-identical to before. The branch hits count under the sound limit, so `--solo shots`
  with and without the verge differ by the stones too and do not isolate them.
- Verge, on its side (ours, 2026-11-15, user: from the side it is on; not judged by ear yet): a contact carries
  its placement's position (`Touch::at`), and the camera hears it on that side as it does the siren (`world::pan`):
  the loops on the contacts' mean side by their depth and density (`Command::Pan`, kept while they fade), a branch
  hit on its own (`Command::HitAt`); bushes under the wheels alone play at the car. The same drive with the
  contacts 1.4 m to a side of the car: in the car the near channel as before and the far one 5 to 8 dB under it,
  from the chase camera 6 m behind 2 dB (the placement is 13 degrees off the camera's axis). `--verge`'s CSV and
  `verge_probe` carry `x,y,z`.
- Verge, a placement's own footprint (ours, 2026-12-29, user: brushing where nothing is, Bois de Bié): the body meets a
  line with a thickness (`Post::along`, `Post::thick`, from the mesh's box as it stands), no longer the cylinder round
  it, and hears it at the line's nearest point. Modded stages mark long thin panels `Bendable_Tree`, 2 to
  53 m (map 519: 0.2 m thick, cylinders to 21 m, over the road). Two of the user's drives on 519: 20.0 and 23.0 s in
  contact before, 0.6 and 0 s now; against the distance to the meshes themselves within 0.03 m. Installed `.trk`s: 4068
  vegetation placements over 1 m are more than twice as long as thick, 11 stages have them over 3 m. The echoes take the
  same footprint ("Roadside reflections").
- What the stages give the verge (2026-11-12, `rbr-render` example `verge_survey`: the ground's surface every 5 m
  along the driveline at 4, 6 and 9 m to each side, and the `.trk`'s bush and bendable-tree placements within 8 m;
  one variant a map). 479 of the 501 installed classic maps read (19 `.col` encrypted): grass is 20 % or more of
  the 6 m verge on 70 % of them, rough on 10 %, neither reaches 5 % on 21 % (tarmac, snow and gravel verges); no
  ground sample is a bush surface; no vegetation placement within 8 m on 33 % of the retail and 53 % of the modded
  maps, 5 or more a km on 52 % and 37 %. The 97 installed BTB stages: grass 20 % or more on 68 %, and not one
  vegetation placement (their objects carry no bush or bendable-tree surface), so there the brush and the branch
  hits never play.
- Disc-less contact voices (ours, 2026-12-02, `CarBank::without_audio_dat`, branch `sound/discless-contact`): the
  silent contact fields play our own sounds, driven by the same model and payload as retail (no engine,
  turbo, co-driver, physics or gameplay changes). Rolling/skid loops per surface, a rumble and a wetness loop, 7
  off-road rattles and 14 gravel hits (28 files, 2.2 MB), mono 16-bit 44.1 kHz with equal-power loop crossfades
  (wrap jump 0-3x the mean step, no clicks). Sources CC0 1.0 / CC BY 4.0 Freesound HQ previews only (or
  synthesis for the rumble); builder `scripts/make-contact-sounds.py` (removed 2026-12-07 with its last files,
  now the ElevenLabs set's; in git history), credits in `sounds/CREDITS.md`. Sources match retail `audio.dat` RMS within ~3 dB (gravel -11.6, tarmac
  -14.9, snow -12.6, skid tarmac -7.9, rumble -9.5, wetness -9.1, offroad -14.2, grus -17.9 dBFS). With `audio.dat`
  present the retail voices play: renders byte-identical (3 drives, SHA256). In-game (disc-less BTB autopilot
  drives, 14-20 m/s): tyres solo -13.6 (tarmac) to -15.5 dB (gravel, snow), rumble inside -19 to -23 dB
  (silent on tarmac and in dry by design), grus firing (~600 hits/run), off-road on surface 49; full chase mixes
  -11.6 to -13.6 dB, engine fundamental 135-145 Hz, contact solos peak under 1.0 (no clipping). The model's speed
  law is linear to 20 m/s then capped (synthetic speed sweep), skid/squeal engage with grip/slip as retail.
  `rbr-sound --recording` re-steps pace each 7 ms frame over the live step (CLK1, 5.04 NGP periods by cumulative
  rounding; the countdown is ~379 answers again): poses track the recording (map 54 launches within 10 frames of it,
  163 vs 171 m over the first 17 s of drive; map 44 the same shape). Residual NGP-against-1.02 physics drift (metres
  over tens of seconds; the car can beach later in the stage) no pacing can close: bit-exactness against a 7 ms
  recording is impossible at 1/720 s steps, the gate measures it on NGP recordings instead.
  `rbr-sound --btb SKY --surface NAME` renders converted stages (no weather row of their own); no GPU here, so no
  viewer replay drives and no ear check yet.

## Suspension and driveshaft

Mechanics in `suspension.rs` (squeaks, knocks, bottoming, damage call 7, frame folding) and `driveshaft.rs` (clunks).

- Bump-stop knocks (ours, 2026-11-12, user: unrealistic on bumpy tarmac): 1.02 plays every bump word above 0.01 as
  an `IMPACT::RANGED` crash sample at full level, and a strut riding its stop changes the word every step. Now the
  knock is a thud on a car's body (8 embedded CC BY recordings in three strengths, `CREDITS.md`, in place of
  `CAR::SUSPENSION`'s two clipped samples: soft below 0.2 of full, hard from 0.6) at `2 * bump / 0.8` (full from
  1.02's bottoming threshold, where the ranged impact still joins it; the thuds are 6 dB under 1.02's samples),
  one a wheel per 9 frames unless 1.5 times harder; the frame keeps its hardest bump. The
  user's replay (Alpine A110 RGT, Mont Ventoux BTB, 330 s, in the car; `rbr-sound --replay`): 1979 new bump words,
  median 0.037, a tenth above 0.13; commanded ranged impacts 852 to 34, knocks 272 at a median gain of 0.07, 7 at
  full (not in code). The recorded drives never touch the stops (62 drives, 39 min: no bump word changes). A knock
  takes a place at the sound limit as the ranged impacts do (the newest one-shot stops): on gravel the stones held
  the limit and 50 of 139 knocks were refused (the Hassi replay, Lancer Evo II, 305 s; none now, not in code).

## Impacts

Mechanics in `impact.rs` (the step's strongest emit, the crash's layers).

- Crash (ours, for everyone, install or not, 2026-12-28): a hit is up to three samples (`voice::Crash`,
  `sounds/crash/`): a knock, or from a force of 3000 a blow; the body crumpling after it for 1.5 s (from 2000, full at
  8000, again only after 0.5 s or for a harder hit); plastic and glass landing (from 4000, full at 15000). Louder with
  the root of the force to 15000 (11 m/s lost in a step), lower the harder, a little to the side it hits. 1.02's ranged
  sample plays for a hit only in the pure 1.02 bank (`CarBank::install_only`), and still joins the hard bumps
  (`suspension.rs`). `scripts/make-crash-set.py` builds the set from free recordings (`CREDITS.md`). One of them
  opens with its maker announcing the take: `SPOKEN` in the script refuses a cut from there.
  Fitted to 31 onboard crash clips (about 450 hits; measured only, kept outside the repo in
  `~/rerbr-dev/references/crashes`, scripts there), against 41 crash runs over the game's driving: dB under the hit at
  0-15, 20-40, 40-70, 70-120, 120-200, 200-350, 350-550, 550-900 ms, real 0 -4 -8 -8 -9 -12 -10 -10, now
  0 -2 -5 -8 -7 -10 -9 -9, before 0 -1 -1 -1 -2 -4 -12 -15 (one held burst); grain (1 ms power over its 40 ms course,
  std) 0.82, 0.79, 0.60; over the driving 14, 10, 11.5 dB (the clips' hits are the biggest only, the runs' the first of
  each). A real hit raises every octave of the driving alike (6-8 dB, then 3-5 for half a second), and is the same on
  the ground as against a tree or a wall, so the payload need not tell them apart. Not judged by ear.

- Input (2026-11-13): the step's `CSigCarDamage` emits (PEV1, `Inputs::impacts`), not a change of the handler's
  record, which stays after the emit and whose code and tag the functors rewrite without one. A frame of several
  substeps plays its strongest emit. A longer answer's other
  periods carry no events (`Inputs::again`: no impacts, callouts, fires or speech codes). Equal output to the payload
  rule on drive-rcv-help-corolla-34, drive-tanner-damage and RSF drive2 attempt 5, none of which has an impact
  under NGP; a crash is not A/B'd yet.

- A scrape changes the payload every step: Lancer 75-90 s, 371 impacts to 22 (evidence for the spacing rule, not in
  code).
- Level of 1.02's ranged samples (ours, 2026-11-12): one plays at `power / 1000`, full from there (1.02: full from 100); the
  sample follows the power as before. A body scrape holds about 765 (the Ventoux replay, not in code).
- Contact (ours, 2026-11-12): a contact that keeps emitting (held 4 steps past the last emit) plays its first impact,
  then only one 1.5 times harder than the last; the 0.15 s gap applies between contacts. The payload gives the
  contact's point on the body ([0xc..]) but not what it touched, so the road and a bank sound alike. The Ventoux
  replay's contacts are a low front corner for 50 ms at 30 m/s (the nose on a compression) and two longer ones;
  ranged impacts made 261 to 23 (not in code). A loop of metal dragged over concrete (embedded, CC BY) carried the
  contact in between; removed 2026-12-13 (labelled bad, 1.02 has none), so a scrape is silent between its impacts.
- No grunt of the driver on a hard hit (user decision, 2026-12-29: heard as someone calling out in a crash). 1.02 plays one of
  three (`IMPACT::SPEECH`) for each emit over 8000 in the car and empties the speech queue for it; a crash leaves the
  co-driver's notes in the queue (user decision, 2026-12-24).
- The sound's steps are 7 ms periods in the live loop whatever the physics step (`GAP_STEPS`, `HOLD_STEPS` count
  those, not 1/720 s ones). Evidence: `crash_sound` in `crash_runs.rs` (ignored; `CRASH_STAGE`, `CRASH_HIT`,
  `CRASH_CSV`) and `examples/crash.rs` (the emits through `Impacts` and the mixer to a WAV; `--ranged`
  with the samples from before the crash's layers).
- Body slide (ours, 2026-11-12, on trial; user: a flipped car scraping along is not believable): with no wheel on
  the ground (`Tyres::slide`) the contact holds 30 steps, and on loose ground (the wheels' last surface not
  tarmac-first) the gravel skid loop plays under it (`Loop::Slide`, level 2 by the speed, pitch 0.7-1.0; `impact.rs`
  `SLIDE_*`). Fiat 131 on its roof from 110 to 70 km/h (RSF 1075, in the car, the user's replay), measured with the
  scrape loop (removed since) twice as loud under it: before, the mix held its driving level (-12.2 to -14.6 dBFS over
  0.28 s windows, the engine leading, the scrape dipping when the payload paused); after -10.9 to -11.6 dBFS, centroid
  430-730 to 570-770 Hz; not measured again without it. No open recording of a heavy body dragged over a road was found (drum, sheet and tool drags of under
  1 s only). Not judged by ear yet.

## Co-driver

Mechanics in `codriver.rs` (damage calls, countdown), in the built-in voice; the pace notes are a pack's (below).

- 1.02's co-driver voice is gone (user, 2026-12-03: it cannot say all the pacenotes): `audio.dat`'s pace-note words
  (`CoDriver.ini`, `Numbers.ini`, `Speech\PaceNote`, `Speech\Number`) and 1.02's phrasing of PCN1 callouts are not
  read or played. Gameplay still emits the callouts (PCN1) at 1.02's timing. The built-in pack covers every retail
  stage: over the 86 retail `.dls` files (9490 keys) every spoken id and modifier has a take; only ids 13, 21, 23
  and 24 (distance key, start, split, end) have none, and 1.02 said nothing for them either. Every 1.02 range word
  (30-1000) has a built-in call (scratch check, 2026-12-03, not in code).

- Damage call 8 (`gearbox_broke`) comes from the step's `CSigCarDamageSpeech` emits (SIG1 `speech`, a bit per code,
  counted by the pure watch at 0x4ae0d0), not the handler's speech ring: about 24 damage functors step the ring
  (`E35Ring`, rbr-recomp `RBR_E35_DamageB.cpp`), only `RingStore` (the gear actuator, `+0x3a90` cleared) emits.
  Before 2026-11-13 any first damage said "gearbox broke" while the HUD showed the gearbox fine.

### Over the intercom (ours, an option, 2026-12-27)

Off unless the launcher's Co-drivers page sets Over the intercom (`intercom`, `viewer --intercom on`; `rbr-sound --intercom`):
`mixer/intercom.rs` gives the speech voice, whoever's it is, the band of a helmet's line. In ten onboards with the intercom wired in
(`voice.py`), syllables against their level at 1 kHz: -36 -20 -4 dB at 125, 250, 400 Hz, -12 -24 -35 at 4, 5, 6.3 kHz; ours was
-4 -1 +9 and -11 -15 -24, and is -29 -15 +1 and -11 -19 -36, as loud as before (0.2 LU). Loud and quiet syllables are 6 to 14 dB apart in
theirs and 9 in ours, so nothing is squashed. Not judged by ear.

## Custom co-driver

`custom_codriver::Choice` is the one choice (the `--codriver-*` flags `Choice::set`, voice from `PaceNote.ini` when absent; no
`--codriver-mod`, or the voice `1.02` an old command line names, plays the built-in pack: `Choice::resolve`,
`builtin_plugin`, the player's folder's `codrivers/Built-in`, else the crate's `sounds/codriver`); `CustomCoDriver::load` and `load_for_hud` take `(data, stage, choice, callout_time)` and look up the stage's notes themselves. The viewer loads twice (sound and HUD live apart: the player owns its co-driver, the HUD one has no voice) from the same choice and callout time.
Mechanics in `custom_codriver.rs` (window, spoken call, sticky rules, preview in `preview.rs`, HUD integration);
pack layout in `rbr_formats::pacenote`.

- A call says all its 1.02 modifiers, "long" first, then in the plugin's order (`Note::modifiers`; ours, user decision,
  2026-12-24): the plugin says the first set bit only, and nothing when that bit names no call, so "long, tightens" lost
  its "long" (91 notes on 44 of the 86 retail stages carry two, 87 of them that pair).
  Of two that contradict the cautious one is said (`DONTCUT`, `TIGHTENSBAD`), as the HUD marks them.
- Test install (2026-10-26): all 17 styles and both range sets load the same packages, so the voice decides the words
  (`Janne Laahanen EnNu A`: Descriptive ids on numbered takes, `six_left` for EASYLEFT); the launcher hides the style
  and range rows when the sets say the same (data observation, not in code).
- A style is written for one voice's file names. On the test install the Janne pack rewrote every style to its own
  packages, so `english/male/steve` (stock names: `hairpin_left.ogg`, `120.ogg`) has files for 139 of 539 calls and
  says almost nothing, as the plugin would; Janne has 466. Nothing is filled from other packages: their ids mean other
  corners per style. The launcher pairs each voice with its best style by `codriver::coverage` and lists a voice
  under 60 % in every style as incomplete (steve here); the summary says so with a "Use the built-in voice" button,
  and "this style is made for another voice" for a style picked under Advanced (2026-12-04,
  [cameras-hud-launcher.md](cameras-hud-launcher.md)). What the game plays for a voice and style is unchanged.
- Owned copies: Janne V3 with Tanner LuppisV3 loads 1,154 samples without a game install configured; a 40 s constant-speed
  preview gives the same 47 calls and byte-identical WAV as the source pack (local copied-pack review, 2026-10-22).
- Built-in pack (2026-12-01, user decisions): Kokoro-82M's (Apache-2.0) voice bm_daniel, rendered offline by
  `scripts/codriver-tts/build_pack.py` from `scripts/codriver-tts/calls.tsv` (Pacenote call name, id, link, phrase:
  every id the Pacenote plugin's English styles define but `LINE_CHANGE`, `NIU_HAE` and `NIU_HANG`, 528 calls,
  corners in the Descriptive convention with each grade its own word, hairpin and
  one to six and flat, the 90 as "two"; every 1.02 modifier; and/into/onto as links; distances 30-200 in tens, 250
  to 500 in fifties, then hundreds to 1000). A normal pack in the format `custom_codriver` reads; the launcher's
  `build.rs` zips it into the binary and `codriver_packs::builtin` installs it through the normal import path on
  first run, once. `builtin_pack` records the installed voice (`kokoro-daniel`; `on` was SentientMattress's CC BY
  pack, the default from 5a until this): an earlier voice's pack is replaced where still installed, a deletion
  stays deleted, and the player's choice stands. At first install it becomes the chosen pack unless the settings
  already choose one (a saved `codriver_pack`, `codriver_voice`, non-default `codriver_style`, or the co-driver
  off). Rendering: no punctuation (with "." or "!" Kokoro releases a final consonant into a vowel, "jump" heard as
  "jumper"), speed 1.45, the creaky voice it ends words with (an octave drop) faded (WORLD F0), then pitch +7 %, 4:1
  compression, a 300 Hz-3.4 kHz radio band, -16 dBFS RMS. Each clip is transcribed (faster-whisper small.en) and a
  slower take (1.35, 1.25) replaces one not heard as written: 391 of 481 heard as written; the rest are homophones
  or near ("brake"/"break", "bale"/"bail", "at" heard as "and"/"a", "black eyes", "one 30"); not checked by ear.
  The countdown's one to three, its go and the eight damage calls are the same voice (`EXTRAS`, no ini entry), and
  `CoDriverBank::builtin` plays them install or not (2026-12-02, the plan's Direction). Tanner drives 132 calls,
  Bareyo 163; every English plugin id has a call (`tests/builtin_pack.rs`, `RBR_RSF`; plugin 2.0 has `FULL` at 214 and
  `WALK` at 383, not 2048: both ids are in the table). Over the 185 note files
  installed here (19177 spoken notes) only ids no installed style defines stay silent: 762 notes in 14 files, 13
  of them Estonian stages using 1103-1917 (not in code). A re-render gives the same audio for every clip but four,
  where the Whisper check picks another take (`bumps`, `care`, `one_thousand`, `to_three_plus`); the committed
  takes were kept.
- Built-in call styles (2026-12-02): five styles in the one pack, as the RallySimFans plugin ships its own
  (`config/pacenotes/<style>.ini`, the plugin's names, which the launcher's Corner numbers row labels): `Rbr.ini`
  (default, as above), `Numeric-Swapped.ini` ("Left six"), `Numeric-Descending.ini` (six tightest, "Six left"),
  `Numeric-Descending-Swapped.ini` and `Descriptive.ini` (Janne Laahanen's Words: Hairpin, Bad, Square, K, Medium,
  Fast, Easy, Flat; "Easy left"). The 73 calls that say a corner grade (`GRADE` in `build_pack.py`: corners, plus
  and minus, "tightens to", "to", scale grades) are restyled per style from `calls.tsv`'s phrases, each style with its own call names
  (`NS_`, `ND_`, `NDS_`, `DE_` plus the plugin's) so `strings.ini` says each style's texts; every other call and the
  ranges are shared (`packages/calls.ini`). Each style defines every id of the default (`tests/builtin_pack.rs`).
  73 new clips (+0.6 MB), 14 of them not heard as written by Whisper ("K" is said "kay", "Right two" heard
  "ride 2"; not checked by ear). Not offered: Simple (a voice folder's name in the model, so a second set of clips)
  and Numeric B (Square among the numbers). A pack with several styles starts on its default, whatever sorts first
  (`CodriverMods::style_for`); `build_pack.py` keeps clips already in `--out` (`--fresh` renders all).
- No aliasing (2026-12-02, after a drive heard "hairpin" for the half-step corners): every call says its own words;
  the plugin's `+` grades read as "<grade> plus" as its texts do (`1 Left+` MINUS, `Hairpin Left+` VERYSLOW, `5 Left+`
  QUICK, `4 Left+` EM, `6 Left+` FLATMINUS; before, hairpin, hairpin, five, four, "flat minus"), and Go straight,
  Caution water, Deep dip (Finnish "sumppu", guessed), Jump dab, Over jump dab, "extra long" (the plugin's profane
  text), Scale plus/minus each got theirs. Calls that share words are the community's one-clip twins (`TWINS`, the
  NIU and NOLINK variants); `build_pack.py` stops on any other repeat. Runtime: a call with no take is skipped,
  never filled from another voice (`Voice::skipped`, logged once at load: `co-driver: voice V has no take for
  A, B: skipped`); a note whose id the pack lacks is silent. `tests/builtin_pack.rs` checks every style: nothing
  skipped, no shared clip but the twins.
- Level (ours, 2026-12-06, user: the built-in voice was too quiet against other packs): every voice plays at
  `data::SPEECH_LEVEL` (-12 dBFS RMS over 20 ms frames above -50 dBFS) with one gain per voice (`level_speech`, at
  `Voice::load`, and on the countdown and damage calls). As decoded the packs' median speech was -16 (built-in),
  -5.9 (Janne EnNu A), -4.5 (JanneLaahanen), -9.2 (steve), -14.5 (christophe); levelled -11.7 to -13.6.
- The countdown and the damage calls are `codriver.rs`'s, in the built-in voice whatever the pack
  (`CoDriverBank::builtin`, install or not). The viewer HUD follows the pack's fired calls without an audio device
  (`use_custom_hud`).
- TTS co-driver (5b, research; 2026-12-01): one complete voice, no mixing. `scripts/codriver-tts/`
  holds the generator input (`vocabulary.tsv`: 712 clips ranked by usage from the MyPacenotes
  census, phrase wording from RBR CoPilot's MIT English with numbers as words, plus pack-only rows for
  onto-gravel/tarmac/snow) and `render.py` (offline Piper TTS, a dev tool: `rhasspy/piper` is MIT,
  `piper1-gpl` GPL-3, neither shipped). Licence conclusion: public-domain/CC0 single-speaker Piper
  voices ship freely (en_US-bryce/norman/john, ljspeech, kristin; en_US-joe/kathleen; Apache-2.0 en_US-sam;
  Kokoro Apache-2.0 with stated permissive training data), CC BY 4.0 voices with attribution (en_GB-cori,
  libritts(_r), vctk; jenny_dioco's custom permissive terms); no to NC/SA sets (ryan, hfc, semaine), the
  research-only Blizzard lessac set, All-Rights-Reserved apope, and share-alike OpenSLR 83 (both en_GB
  dialect voices); arctic mixed and amy/danny ambiguous stay unclear. Auditioned 26 clips at length_scale
  0.85 in bryce, norman, ljspeech and cori (`/tmp/codriver-tts/`, not kept): norman rambles on one-word
  calls ("jump" 3.9 s, "and"/"fifty" 2.4 s), the other three are clean; recommended bryce (public domain
  US male, single speaker, brisk 20.6 s per 26 clips), radio band-pass tried (300 Hz-3.4 kHz: -6.8 dB RMS,
  mostly low-end out; unjudged by ear). Full vocabulary renders in 2m17s wall per voice (~10 min audio,
  35 MB WAV+OGG). Open: which voice ships, grade words (numbers vs Slow/K/..), and the ear check.

## Countdown

Mechanics in `codriver.rs` (HUD codes, `CSoundFX`, late-join skip). No finish sound. A restart (`Player::restart`,
from the viewer's `restart_live`) clears the damage-call latch, the mod's fired notes and the doors (ours: the player
outlives the drive).

- The go is the voice's own word after its three, two, one (2026-12-29); 1.02's `GO` sample is another person's "Go!" at
  8 kHz, and ours was a beep. It goes before any note that waits.
- A jump start ends the countdown at once: the marks it jumps are not said (they came as one burst of three, two, one, go
  with the car already moving; 2 of 4 replays had it).

## School speech

Mechanics in `speech` (`Speech::School`), `data::SchoolBank`, the mixer's queue and `rbr_render::sound::SchoolSpeech`.

- Handler `E25School::OnSignal` (0x4b8200, `RBR_E25_School.cpp`): `{0,0,0,raw 0}` stops the playing word and flushes the queue (`S10` + `SpClearAll`); a nonzero raw runs `E25School::M80c0x` (0x4b80c0) over the NUL-terminated digit string (4-character slots, each `atoi`'d, `digits[3] == 0` ending it), which flushes the pending queue and queues each id at priority 1; kinds 4/5/6 queue one id at priority 0 from `sub`-indexed tables (4: 499, 242, 236, 500; 5: 468, 235, 495, 496; 6: 317, 467, 497, 498); kind 1 queues `M8160[bank]` at priority 0; kinds 0/2/3 without raw are silent.
- Senders: every school-flow step emits the stop; `CReplayManager::Trigger` (0x4992a0, `RBR_E19_School.cpp`) emits `{2, i, 0, pair.code}` per tripped pair, the code the digit string's offset in the lesson `.dls`'s table-7 string block (`ReadStream` 0x498840, `E12_AnimSet::BlockAddB` 0x475c90); the end pages emit kind 4 on failure (`CFailedSchoolExplanationUI::Vf04` 0x542aa0) or by grade, 0 to 4, 1..3 to 5, 4 to 6 (`CRSEndTrialUI::Vf04` 0x5a2510, `CSchoolAwardUI::Vf04` 0x5a26a0), with `sub = rand & 3`.
- Rust (`rbr_school::speech`): `speech_ids` follows `M80c0x` exactly (C `atoi` per slot), the `.dls` string block rides with the run and the pair code is its offset (block base 0); SCH1 carries the frame's stop and `Trigger`'s ids; `Speech::School` plays `Audio\RS\ENG\<id>.ogg` (English only), priorities 0/1 through `SpInsert`'s `speech_slot`, `FlushSpeech` for the pending-only clear; the co-driver switch does not mute it and the co-driver volume applies.
- Inferred: kind 1 plays once per brief (`BRIEFING[lesson]`, no sender reconstructed); each SCH1 state change stands in for the flow steps' stops; the results page's `RallySchoolSound` `{2,1,0,lesson}` emit is left out (its payload contradicts the handler).

## World and ambient

Mechanics in `world.rs` (wind, birds, siren) and `mixer/rain.rs`. The siren plays only in `rbr-sound --camera
trackside` (the binary has no replay cameras); the wind in every camera, the birds outside the car.

- Rain in the car (ours, realism, 2026-11-05; `world::cabin_rain`, `Command::CabinRain`): two recordings from inside
  parked cars (light rain from the driver's seat, heavy rain on a roof; `sounds/CREDITS.md`) replace 1.02's
  synthesised stream there; outside the car the synthesised one stays (a 300 Hz rumble, but no outside recording
  was clearly better, and outside the car the wind and tyres cover it). The drops hitting the car go as the glass
  model's, `amount / 100 * (1 + speed / 28)` (light standing 0.5, heavy 1); heavy takes over from light over 0.5 to 1
  by equal power, the level is its square root (at most 3) times 1.6 and the `Rain` amp, the pitch +12 % by 30 m/s.
  No cabin low-pass (recorded inside). Snow plays none, as before. Same drive, heavy rain: at idle the mix +1.5 dB
  (+5 dB at 200-600 Hz) over 1.02's stream, at speed +0.2 to 0.5 dB (the engine and tyres cover it); 1.02's light and
  heavy streams measure the same.

## Scripted and service park

`scripted.rs` handles the helicopter, bird hit and incident. In the launcher the park plays on Championship and
Setup while a repair stop is open and the viewer is closed (`pages.rs`, `championship_page/launch.rs`). Service is
20 minutes halfway through a leg, rounded up, and 45 between legs, never at the finish or on a Super Rally rejoin
(`rbr-season/src/event/build.rs`). `menu.rs` plays the fan and wind under metal hits and an impact wrench made from
dog ring strikes and a valve hiss. The wrench rate and mix levels are guesses. Co-driver previews share that output.
The `menu` example renders it without an install.

## Disc-less world and effects (ours, phase 4c, 2026-12-02)

Superseded by the ElevenLabs set (below); kept as the record of 4c (its script went on 2026-12-29).

`CarBank::without_audio_dat` fills every non-contact, non-engine voice it left silent with our own embedded
sounds (`sounds/CREDITS.md`, built by `scripts/make-discless-world.py`): Freesound CC0 previews where the voice
is acoustic (wind, 7 birds, siren, helicopter hover loop, bonfire fire, VW starter cranking, two grunt screams),
seeded synthesis where it is tonal or mechanical (3 gear clunks, transmission whine and turbo whistle
loops, blow-off, 13 driveshaft clunks, 8 dog rings, 11 + 11 exhaust pops, 6 bangs, cooler hum loop, 18 squeak
chirps, bird-hit thump; the gravel hits are 4b's recorded 14); the wiper array reuses the glass recordings (one stroke of the motor
whir, the two wet strokes). Counts match retail except the gravel hits (14 of 20); each file sits at its retail voice's measured RMS
(±1 dB). The ranged crashes stay silent (no clean source, ~0.4 MB more); engine, tyre/surface voices and the
co-driver are other phases'. With `audio.dat` present the retail path is untouched (rbr-sound render of 60 s
of drive-tanner-damage, chase and cockpit, byte-identical base vs branch). Disc-less tanner-damage (no
`audio.dat`): base renders digital silence both cameras; branch plays wind/whine outside, cabin wind and gear
clicks inside, 16-18 birds and the gravel
pops (`/tmp/discless-world/`). Loops wrap at 0.00xRMS (baked crossfades); renders are bit-reproducible.

## Disc-less ElevenLabs set (ours, 2026-12-07, branch `sound/elevenlabs-set`)

The user's ElevenLabs takes (64 in two batches, 48 kHz stereo, `~/Projects/rerbr-sound-sources/elevenlabs/`, outside
the repo; made on a paid plan, `sounds/CREDITS.md`) replace the rejected disc-less fill. `scripts/make-elevenlabs-set.py`
builds `sounds/elevenlabs/` (167 mono 16-bit 44.1 kHz WAVs, 7.0 MB) from `scripts/elevenlabs-set.tsv`, one row per
file: cut, high/low-pass, shelf, playback rate, fades, loop end searched within 40 ms for the best match and
crossfaded, level. Deterministic (rebuilt twice, same bytes). `scripts/elevenlabs-candidates.tsv` builds the
candidates the user has not chosen (not embedded).

- Mapping (one take per voice set): tyre loops roll gravel/tarmac/snow and skid gravel (skid snow is the snow take
  at 1.15x, +5 dB above 900 Hz); wind (outside take), helicopter, transmission (955 Hz whine moved to retail's
  742 Hz) and turbo (600 Hz whistle moved to retail's 2 kHz: the mixer's pitch is a rate on the sample), cooler
  (the steam take's hiss, 250 Hz high-pass, +6 dB above 4 kHz: retail's is a hiss, centroid 11 kHz); ignition, blow-off, bird hit, 7 birds; 3 gear changes, 13 driveshafts and 8 dog
  rings (one clunk / clank, pitch and sub-hit variants), 11 + 11 pops and 6 bangs (the 8 pops of the antilag take),
  18 squeaks (slices of two creaks), 20 gravel hits (stone spray: ticks and clusters, retail's count); the ranged
  crashes, silent disc-less before (01-06 light knocks, 07-20 the heavy-impact take: `ranged_index` picks light to
  heavy).
- User's verdicts (2026-12-07, by ear): kept for every install, ours and retail, the tarmac squeal
  (`skid_tarmac.wav`) and the water (`splash1-3.wav`, `wet_road.wav`; the splashes went 2026-12-13, below); the verge replaced for every install, not
  behind the switch (below); no verdict yet on the scrape (removed 2026-12-13, below), the bump-stop thuds, the in-car rain and the wipers, which
  stay as they were (candidates on the listening page).
- Verge (every install, `verge.rs` unchanged): `grass.wav` from the long-grass take (5 s loop, 250 Hz high-pass),
  `brush.wav` from the brush take, eight branch slaps (removed 2026-12-14) from the one branch take (two start points, the crack and the
  thud after it, rates 0.86-1.18, loudest 0.3 s at -17 to -21 dBFS; the hits take them in turn). Same levels as the
  files they replace (-16.5 dBFS RMS loops, loudest 0.3 s around -18). The retail path changes on verge contacts
  only.
- Hooks of the second batch, our set only (the retail bank has neither, so nothing changes there): in the car the
  gravel hits play our `grus_inside01-20` (cut from the cabin-stones take at the retail `Grus` lengths and levels,
  `mixer::bank_of`), still through the shell filter (`cabin_hit`); the cockpit rattle (`cues/cabin.rs`,
  `Extra::CabinRattle`, an extra since 2026-12-07; the cabin-rattle take, 6 s loop at -20 dBFS, 150 Hz high-pass): in the car only, 0.35 times
  linear ramps of the speed (2-20 m/s) and of the four struts' mean speed (0.04-0.25 m/s, a smooth road at
  0.3 of the level; instant rise, 0.3 s fall), pitch 0.9-1.1 to 30 m/s. Strut speeds measured in the car at speed:
  0.05-0.10 m/s on tarmac and snow, 0.10-0.15 on gravel, 0.2-0.3 over bumps.
- Takes with no voice: rock, fence, barrier and snowbank hits (the impact payload names no object or material),
  wooden bridge and cattle grid (no such surface or placement), stone hit and underbody hit (the gravel hits and the
  knocks play), and by verdict wet road, skid tarmac, water splash, body scrape, cabin rain, wipers (candidates). The
  rest of the unused takes play as extras (next section).
- Old fill kept: the shared voices above. The engine fire is a take since 2026-12-14 (below). 1.02's `siren.wav` is a
  fan's air horn (a steady stack on 300 Hz), so ours is the crowd's (`Extra::AirHorn`), for every install (2026-12-29).
- Levels: loops and longer one-shots at retail's file RMS, our shared voices at the file they stand in for, all
  within 1 dB, through a look-ahead limiter (at most 8 dB by default). Retail's short effects are clipped dense
  bursts the takes cannot reach: gear changes, pops, bangs, dog rings and driveshafts are matched by the loudest
  10 ms (or the retail file's length) with up to 15 dB of limiting, and still land under: gear 2-3 -2.5 to -3 dB,
  pops -1 to -5.5, bangs -4.5 to -6.5, transmission -3.5, light knocks 05 -0.7, cabin stones 13 and 16 -0.8 and -1.9
  (whole-file RMS lower again).
- Loops: every seam's sample step is 0.1-2.5x the steps around it, its level step and spectral flux rank under the
  97th percentile of the loop's own (`--report`); doubled loops show no seam in a spectrogram.
- Until 2026-12-13 ("Ours for everyone", below), with `audio.dat` and no switch the retail path was unchanged away from the verge: SHA256-identical renders main
  against the branch (60 s each: tanner-damage chase and cockpit, gravel impreza03 chase, wet corolla cockpit; no
  verge contacts). With nine scripted contacts (tanner-corolla, `--verge`) the renders match main up to the first
  contact; the verge alone (the render minus the drive without contacts) sits 15 to 30 dB under the mix before and
  after, in the car 3 to 5 dB louder now. With the switch the mixes sit within 0.3 dB of retail (the engine leads);
  disc-less, the new set's mixes are within 1.2 dB of main's fill, snow in the car 1.7 dB quieter (the cabin stones
  lose more to the shell filter). Listening set `/tmp/elevenlabs-set/listen/index.html` (not kept). Not judged by
  ear yet but the user's verdicts above.

### Tone, decay and the re-cut hits (2026-12-07, branch `sound/drive-feedback`)

The user's first drives with the set (three replays, the Spa stages in rain, in the car): off-road sounds weird and
crackling, the car's inside "a bit off, like the engine", impacts poor, pops too quiet. The set was level-matched
only. Measured per mixer layer on the Fiesta replay (`rbr-sound --replay --solo`, 136 s, in the car) against the
install's voices, and per file:

- Tone: the tarmac roll 6-7 dB over at 100-160 Hz (the engine's firing note) and 4-6 under at 300-400 Hz, the loops
  3 dB under from 200 Hz to 1.6 kHz, the gravel roll and the off-road fill 10-15 dB brighter above 2.5 kHz, the wind
  34 dB brighter, the pops 5-10 dB duller. Now each row's `tone` holds its 1.02 voice's band shares (octaves for
  one-shots, third octaves for loops) and the builder equalises the cut onto them (+12 / -30 dB a band). A file's
  worst band error fell from 18.7 dB (median) to 5; every layer of the drive is within 3 dB of the install's in
  every third octave and within 0.4 dB overall (loops, tyres, wheel, shots). The whole in-car mix (viewer render)
  is within 2 dB a band but 40 Hz at speed (+2.5, the cabin's air).
- Decay (`shape`, one-shots): the crashes started 25-47 ms after the file's start and held their level; the bangs
  were one 20 ms pop where 1.02's hold 100-200 ms. Hits are cut 3 ms before their onset, brought to the 1.02 voice's
  loudest 50 ms (limiter, then `clip`, a tanh clipper: 1.02's are clipped bursts) and turned down along its decay
  (the time within 6 dB and within 20 dB of its loudest).
- Crashes: 20 from five takes by weight (light knock, underbody, barrier, rock, heavy impact). Off-road knocks,
  rumble and wetness are now takes as well (underbody and light knock; the gravel roll's later stretch; the wet-road
  take), each at its voice's tone. Bangs: the take's first pop over the underbody or heavy-impact hit (`mix`).
- The bodywork rattle ran 60-75 % of each drive from the first touch: silent at "light" now. On these stages
  (BTB: no vegetation placements) the verge never played; elsewhere a bush no longer plays the branch crack and a
  tree's are 0.25 s apart at least.
- Not judged by ear. Left: the stones' low end (the take has none under 800 Hz, the boost stops at 12 dB), the
  squeaks (1.6 kHz creaks where 1.02's are 12-15 kHz chirps), wetness 1.1 dB under.

### Replaced takes (2026-12-14, branch `sound/replace-takes`)

The user's new ElevenLabs takes (48 kHz stereo, `<voice>_02.wav` in `elevenlabs-set.tsv`; the source folder is the
user's, outside the repo) in place of: gravel and snow roll and skid loops, helicopter, engine fire (was the
Freesound bonfire), blow-off, pops, bangs, squeaks, in-car stones (`grus_inside`), wiper motor and wet strokes (were
domenicodr's CC0; the dry scrape stays). Rows built alone (the 2026-12-07 takes are no longer on disk).
- No `tone`: the takes keep their own balance (the user picked them by ear); levels at the old rows' targets.
- Misfire take: one clean bang (0.41 s); the pops are 35-45 dB under it, so bangs 1-6 are the bang at the old
  pitches and the 22 pops its attack held to retail's decay (`shape`). Pops 1.5-2.6 dB under target on 8 of 22
  (the `shape` trims the loudest 10 ms).
- Squeaks: the take's nine creaks at 0.92 and 1.08, stored at twice the rate (`squeak` plays at 0.5).
- `grus_inside`: the take's seven clean hits at 1, 0.9 and 1.1, at most 0.2 s; 16 and 18 stay 2.4 and 3.7 dB under
  (single hits against retail's multi-stone files).
- Blow-off: 1.6 s of the hiss; replaced on 2026-12-29 ("Ours for everyone").
- At the time only the wipers of this batch played with an install. Not judged by ear.

## Extras, cues and the frame context (ours, 2026-12-07, branch `sound/architecture`)

The cues play in every drive. Only the offline comparison bank leaves them out.

- `extras.rs`: one table, a row per sound (file under `sounds/extras/`, loop or one-shot, where it is heard from, the
  volume lever). The files are embedded, so a row without its file does not build; a test holds every file to a
  row and a line in `sounds/CREDITS.md`. Built by `scripts/make-elevenlabs-set.py --table
  scripts/elevenlabs-extras.tsv --out crates/rbr-sound/sounds/extras`.
- `Command::Extra { extra, gain, pitch, pan }` and `Mixer::extra` play them all. Heard `Cabin`: in the car only, as
  recorded. `Car { range, shell }`: at the car's side with the distance gain of its range, in the car through a
  low-pass at `shell` Hz. `World { inside }`: the cue gives distance gain and side; in the car a 1500 Hz low-pass at
  `inside` of the level. Loops live in their own map, one-shots in their own list (8 at once, a ninth is skipped), so
  the retail one-shots' count under the sound limit is untouched.
- `cues/`: pure rules, one module per part of the drive, stepped by `Cues` after the retail models. They read
  `cues::Step` (the car's state, the step's impacts, the scene, the frame's context, the sky) and keep only their own
  state. The ones that pick have their own seeded numbers, so the shared `rng` and every retail command stay as they
  were (test `the_cues_add_the_extras_and_change_nothing_else`). A loop is sent when it changes; `restart` clears the
  passes, timers and damage seen.
- `context.rs`: `Context`, what the sound hears of the stage about the car, built once a frame by
  `rbr_render::sound::context` and handed to `Player::set_context`: water, glass, verge, the woods (`Roadside::woods`: scenery 4 m tall
  or more within 30 m, 10 of them full) and the people. The default plays as 1.02. The car's own state is in its record ("Architecture"),
  so a drive rendered offline (`rbr-sound`) has the handbrake, the brakes' squeal and the loose panels too, but nothing of the stage.
- People (`rbr_render::people`, read at the stage's load): our figures on a 1.02 stage (`Characters::crowd`,
  marshals and photographers; track 54: 14 people in 8 groups) and a BTB stage's scenery people
  (`rbr_btb::people::groups`: placements whose material names people, a figure 1 head, a panel its width / 0.6 m, at
  most 40; joined within 12 m; Bareyo: 235 people in 42 groups). No figure is added, moved or hidden for it.

| Extra | Cue | Rule |
| --- | --- | --- |
| `CabinRattle` (cabin) | `cues::cabin` | speed 2-20 m/s x road roughness (the struts' mean speed), as before the move |
| `Handbrake` (cabin) | `cues::car` | once per pull past 0.5, armed again under 0.2 |
| `BrakeSqueal` | `cues::car` | brake pedal 0.05-0.4, rising 0.3-1.5 m/s, gone by 5-10 m/s, 0.15 s follow |
| `CoolingFan` | `cues::car` | after 15 m/s was passed: on 3 s into a standstill, off above 8 m/s |
| `GlassCrack`, `GlassHit` | `cues::damage` | `CSigCarDamage` code 3 (windscreen), 4 (side or rear window); one per 0.4 s |
| `LoosePanel1`-`6` | `cues::damage` | bodywork level over "light" (medium a third, lost full): a knock as a strut's jolt over 0.25 m/s stops growing, once more by the bounce, and at speed by the air (15-40 m/s, up to 1.2 a second) |
| `Puncture`, `RimTarmac` | `cues::damage` | a tyre bursts as it is cut; on tarmac its rim by its load (full at 2 kN, as the sparks) and wheel speed 1-20 m/s ("A flat tyre") |
| `CabinWind` (cabin) | `cues::weather` | 30-160 km/h, over 1.02's wind voice |
| `OutsideRain` | `cues::weather` | with rain, by the square root of its amount; silent in the car |
| `Thunder` | `cues::weather` | heavy rain only: first after 15-45 s, then every 30-90 s, seeded |
| `Forest` | `cues::weather` | the woods measure, 2 s follow; silent in rain or snow, with the sun more than 7 degrees down and over snow (`Roadside::under`; the single birds too); 12 dB down with the car within 15 m of the camera (none from 80 m) at 20 m/s (none under 3) |
| `Spectators` | `cues::crowd` | each spectator group by size (12 full), camera distance (10-120 m) and the car's (15-70 m) |
| `AirHorn`, `Cowbells` | `cues::crowd` | a pass (car within 45 m above 8 m/s) of 3 or more spectators: a quarter of the passes each, 2.5 s apart |
| `Whistle`, `Shutter` | `cues::crowd` | a pass of a marshal: 3 in 8; of a photographer: 3 to 5 frames 0.16 s apart |

- Levels (not judged by ear): the extras alone render 30 to 49 dB under full scale (`cargo run -p rbr-sound
  --example extras -- DIR`, scripted scenes in the car and outside). On drives with our set (branch minus main, 60 s):
  the cabin's air 23 to 30 dB under the in-car mix at speed, the fan 19 to 22 dB under an idling car's mix, the
  rain outside 14 to 25 dB under a chase mix. `rbr-sound` runs the cues with the default context (the cabin's air,
  the windows, the rain, thunder, the fan); the rest needs the viewer's frame. `--log` lists the extras' commands
  with the one-shots.
- The loose panels are the user's perfect take, cut into six of its knocks (2026-12-29): as a loop it beat the same 17 knocks every 5 s
  whatever the road did. At 0.75 damage in the car, `rbr-sound --damage 0.75`: 1.5 to 4 knocks a second with their bounces, the loudest hundredth of
  25 ms windows 6 to 15 dB under the drive. No recording of one was found.
- The place about the car (2026-12-29, the game's own mix from the viewer's `--video` of a tarmac drive, `--volumes` with and without the
  surroundings, against 17 roadside clips): between cars the real place is 17 to 21 dB under a passing car (41 at most), its 4 and 8 kHz octaves
  39 and 50 dB under. Our birds were 31 and 42 beside a car at full throttle, now 41 and 48. The spectators are 14 to 18 dB under a chase drive
  at their loudest and 20 in the car: left.
- The beds out on the stage (woods, spectators, rain: `LoopVoice::bed`) play in stretches from here and there in their recording, each
  faded into the next over 0.4 s (2026-12-29): the woods' 14 s of birds came round some 20 times a stage in the same order.
- **A flat tyre** (2026-12-29; the physical car's alone, from each wheel's lost air and rim load. NGP cuts no tyre: its "lost" one is a worn tread,
  which burst and ground here before). Onboards with a flat, measured against the same car whole: at racing speed (three) no change on tarmac
  and 1 to 2 dB at 4 kHz on gravel, no beat down to 14 dB under the car; the bang is at the hit itself (one clip). After some 3 km the tyre is
  in rags: slow and off the throttle the car's sound swings with every turn of the wheel, 3 to 4 dB at 40-350 Hz and 4 to 8 dB over 1 kHz, a
  swish for half the turn and no slap (one clip, tarmac; none in five others). On the bare rim on gravel +3 to +6 dB, the most at 4 kHz (one car).
  Ours: the burst at the cut; whole to the ear for 1 km without air, in rags at 3 (`flat.rs`, G between those clips); the rags (`RAGS`)
  swing 1 to 6 dB under 350 Hz and 5 over 1 kHz on tarmac; a rim at full load on gravel (`PLOUGH`) gives +3, +4 and +6 dB at 1, 2 and 4 kHz racing,
  and nothing at 125-250 Hz, where our engine is louder. In the car only; not judged by ear.
- A 1.02 stage's `.lbs` has no spectator item, so its crowd cues are whistles and shutters only.

## FMOD cars (ours)

Mechanics in `fmod.rs` (block, parameters, pauses, bank levels, `LOUDNESS`), `mixer/fmod_mix.rs`, `mixer/dsp.rs`; bank
layout in `rbr_formats::fmod`. The car's bank can replace the voices it supplies. The game fills the rest from its
embedded set and uses a default engine if the bank is missing or unreadable.
A bus with nothing in it takes its level at once (`Tree::set_gain`): sliding there from full, a drive with the Fiesta Rally2's bank began with a
thump 11 dB over its idle, and a gear change or backfire after a silence began at an old level.

- NGP's FMOD output sits 6.8 dB (car) and 8.8 dB (outside) above ours (not in code).
- An automation's points lie on the property's own scale (a volume's fader, -42 to 10; the `MAP` gives dB), the way between two bent by the first's
  shape (`rbr_formats::fmod::trace`). Until 2026-12-29 we went straight in dB: a crossfade from the closed to the open throttle's recordings lost 10 dB at
  0.2 to 0.4 throttle (median of the 57 banks; the Fabia R5 28), now under 1. The bend's formula is ours: FMOD documents only its sign, and
  the shape its editor gives a crossfade (0.2547) has equal power with it. Falls of 8 dB within a drive: 1 to 15 a minute before, 0 to 4 now, 0 in a public
  video of the original with the same Fiesta Rally2 bank. The S-curve flag (724 points, all shape 0.5) as two mirrored halves is a guess.
- One loudness for every bank (2026-12-26; user: the Alpine sounded much quieter than the rest, all cars should be in one range). The trims
  matched plain RMS at 2000 to 6500 rpm, which takes a low note for as loud as a high one: by the A-weighting the banks lay from -23 to -13 dB in
  the car, the A110 and the Golf at the quiet end. `fmod_loudness` weights as the ear now (`Ear`) and plays 3500 to 8000 rpm, where stages are
  driven (against ten drives' real level: 1.0 dB off by standard deviation, 1.7 before). The targets keep the RSF banks' median where it was.
  By Zwicker's loudness (ISO 532-1; one trace, in the car) RMS says nothing of how loud a bank is (r 0.14), the A-weighting does (0.79). Our six
  cars' engines went from 81.1 to 87.8 phon to 83.3 to 86.3. Whole mixes in the cockpit, the user's drives on RSF 299 (A110, 037, Sierra,
  Saxo): 89.2 to 92.9 phon before, 89.7 to 91.7 with the whine's change above; the Sierra's drive with eleven RSF banks 89.3 to 91.6. Not judged by ear.
- `rbr-sound --replay X --car-bank Y` plays one drive with another car's sound: how those were compared.
- Checked: gvrc's C2 S1600 bank loads (not in code).
- Checked: all 63 banks on this machine (57 RSF, 6 gvrc) carry `event:/wheel` with 2-4 layers over `brake`
  and `wheel_speed` (2026-11-04); its four instances play with per-wheel speeds and the brake. Renders of pack cars with banks (Focus Mk II RS WRC 2006 on drive2/5,
  Fiesta rally3 evo and DS3 R1 on the tanner drive, Evo IX on rsf-test1/1; `/tmp/car-pack-sound/`, not kept)
  command the wheel loops every driving step (`--log`'s `fmod_wheel`) and the solo-`fmod` mix matches the full
  mix, engine-dominated as Sound-C measured the original's.
- Checked: `skid_int`, `skid_ext` and `gear_grind` are empty in all 63 banks (their events reference no
  sheets; the daemon loads neither), so there is nothing to play (2026-11-04, scan, not in code).
- Checked: the `gear`/`state` parameters (2026-11-04). Every bank tiles `gear` [-1, 8] per gear with `state`
  [0.5, 1] for upshifts and [~0.085, ~0.49] for downshifts, which is what the shift logic sends (0.6-1.0 up,
  0.1-0.5 down, else 0); a down `state` of 0.487-0.497 lands in neither, as the daemon's does (inferred from
  the bank ranges and the event structure). A tanner-drive render fires a launch shift's gear shot end to end.
- Loop count and trigger chance (2026-11-09; `INST` +24, +33, `rbr_formats::fmod`): -1 on every long loop of the
  57 RSF banks, 0 on every gear, ignition and blow-off instrument; 71 instruments of the engine, turbo and
  transmission events have 0 (bangs, blow-offs, shift fluctuations), the i20 WRC 2021's `pop B` 2, and only the
  engine events have chances under 100 % (22.5-93; the GC8 555's on-load bang 39.5). Those instruments play once as
  their regions are entered (`Slot::shot`), each draw on the chance; a looping multi instrument plays its playlist,
  another entry at random at each end (ours: modes 1 and 2 not told apart, weights not read). Before, every
  loop-event instrument looped its first recording: the GC8 555 (the bank with the most, 7 one-shots and 6
  playlists) looped 0.3-0.7 s bangs and blow-offs and repeated one 0.55 s pop off the throttle. GC8 on
  `drive-v6-tarmac-impreza00-45` 55-85 s (`/tmp/gc8-sound/`, not kept), lifts over 2650 rpm: in the car the 2-8 kHz
  envelope's correlation at the pop's 0.55 s period 0.53 before, -0.02 now, its level -0.5 dB, the mix -0.6 dB.
  Byte-identical: retail sound and the 14 banks without such instruments (DS3 R1 rendered). Byte 28 (1 on the loops
  and most engine one-shots, 0 on gear, ignition and some backfires; inferred FMOD's sync flag) is not read: a
  one-shot plays to its end.
- FSB5 chunk 14 (Vorbis intra-layers, 2026-11-16): the sample's channels times its value (vgmstream `fsb5.c`). Only
  the GC8 555 has it (28 in-car recordings, 1 x 4, of 58 banks scanned); read as mono they decoded to noise at up to
  +40 dB, clipped (in 4 channels the peaks match chunk 13's, 0.60 against 0.59), and its in-car trim went from 0.095
  to 0.42.
- Aston's `event:/wind 2` (its only wind) is not played: no daemon slot addresses it (inferred NGP-silent too).
- `suspension_damage` (56 banks) is never set by the daemon; ours stays 0 (undamaged), which holds 306_maxi_B's
  one wheel bus-vol at -80 dB (inferred).

- Layout of FMOD 2.03 (2026-12-23, FMT 0x8c against RSF's 0x77; `fmod::RSF_FORMAT`): a `BUS`'s first field and an
  `INST`'s byte 28 are u32, and a trigger range is a condition at the end of `INST`, not in `PMLB`
  (`fmod::trigger_regions`: ranges joined by AND only). All 25 of Bitto69's banks (16 of 0x77, 9 of 0x8c) load and are
  playable; versions between the two are taken as the new layout, none seen. RSF's M3 E30 render is byte-identical.
- `MULTIBAND_EQ` (DSP 36): three of those banks have one, a single 12 dB low-pass band (A110 412 Hz); played as
  `LOWPASS`, its other filter types are not. No RSF bank has it.

## Imported sounds (ours, 2026-12-23)

A bank downloaded on its own (issue 34) goes to the player's `sounds/<car key>/`, one per car (`car_sounds`); the car's
own bank is never touched, and Remove on the car's Sound row brings it back. It plays before `AudioFMOD.ini`'s
`bankName`, at that file's volumes (`catalog::with_player_sound`).
- The Add takes it as an archive or folder (`.bank` with its `.strings.bank`) and refuses one the player cannot play.
- Its car: the only one with a bank of that name, or whose whole name the download has, followed by nothing or a version
  (`car_sounds::fits`); else a dialog asks, likeliest first (user decision 2026-12-23). Most downloads ask: their
  names are short or end in the author's.

## AudioFMOD.ini (ours, 2026-12-14)

NGP's own assignment of banks to car slots (`rbr_formats::fmod_ini`): `[CarNN]` with `bankName` (`AudioFMOD/<name>.bank`) and
`masterVolume` plus a volume per event group (`engine`, `turbo`, `transmission`, `gear`, `blowoff`, `backfire`,
`ignition`, `wheel`, `wind`); the key names are in NGP.dll's strings. A player who copies `AudioFMOD.sample.ini` into
`<player>/cars/AudioFMOD/` and names a bank expects ReRBR to play it (issue 18); it read no such file before.
- Read at every launch from `<player>/cars/AudioFMOD/AudioFMOD.ini` only (`catalog::with_player_sound`; never from an RSF
  install's copy, which RSF rewrites with the last car it started). Only `[Car05]` counts: every pack car races in slot 5.
  A `bankName` found in the player's `cars/AudioFMOD/`, else in the game folder's `AudioFMOD/` (an RSF install's banks),
  replaces the car's own bank (empty keeps it); an archive car has no FMOD sound.
- The launcher says what a start could not give the car, beside the sidebar's "viewer running" and, after it, "viewer exited": a `bankName` found nowhere
  (the car's own plays), or a bank its entry names (`cars.ini` `bank =`, RSF's `audio`: `Car::missing_bank`) that is not
  installed (the default bank plays). Both go to stderr too.
- The volumes are linear gains on the events' gains (`FmodCar::set_volumes`: master times the group's, on the bank and the
  default bank alike), after the `LOUDNESS` trims, which are measured at volume 1. A missing, negative or unreadable
  volume is 1 (inferred: the keys' defaults are not in NGP's files). The launcher passes them as `--car-volumes` (ten
  values, `fmod_ini::KEYS` order) to the viewer.
- Not read: `[Settings]` (`enableFMOD`, `enableLiveUpdate`, `profilePort`), `rsfcarid`, the other slots.
- Not checked against NGP: that its daemon's volumes are linear gains; by ear.

## Assetto Corsa banks (ours, 2026-12-09)

A spec car converted from AC (the converter is gone since 2026-12-24, its cars still run) plays its own
`sfx/<car>.bank`. Read as RSF's, with these
differences (`rbr_formats::fmod`; R2 Ford Fiesta 2020 and Hdt Wdt Toyota Yaris WRC against the RSF 208 R2):
- Names: no strings bank (its `STDT` is empty); `GUIDs.txt` lists `{guid} event:/cars/<car>/engine_ext` and `bus:/grp_*`,
  the guid in FMOD's byte order (first three groups little-endian: the event ids in the bank match). `fmod::guids`
  drops `cars/<car>/`, so the names are RSF's; the file is stored as `<bank>.strings.bank`, which `fmod::strings` tells
  from a real one by its `{`.
- Layout (`FMT` second word 0x46, RSF 0x77; `Objects::old`): `PRMB` name length at 21 (RSF 24), `CTRL` curve id at 48
  (32), `PMLB` placements at 48 (32), each region's start and *length* (RSF: start and end), `BEFB` DSP type at 20 (16).
  The rest (`BUS`, `INST`, `PROP`, `CURV`, `MAP`, `WAV`, `EVTB`, `PMEF`, DSP type numbers) is as RSF's. There are no sends
  and returns. Evidence: the firing line of the render follows 2 x rpm / 60 (below).
- Buses: the mixer's groups (`bus:/grp_engine_int`, ...) are in the game's master bank, not the car's; the tracks name
  them as parents, so `parse` makes each a plain 0 dB group without effects under a master `bus:/`. The groups' real
  faders and effects are not applied (not in the car's files).
- The `SND ` chunk length can run past the file (the Yaris WRC's 35 MB in a 5.5 MB file): the chunk takes the rest.
- Codecs: the R2's recordings are PCM16; the Yaris WRC's are Vorbis with setups 56e8ad09 and 69ef6302, added from
  `fsbex` (`data/fsb-vorbis`). Of 252 AC cars with a bank, 206 are `Bank::playable`; the others: 21 `FSB5: short` (not
  looked into), 15 with Vorbis setup b62ad8df (not in the table), 9 with no `engine_*` recordings.
- Events: 19 per bank, the RSF names with `engine_int/ext`, `turbo`, `transmission`, `gear_int/ext`, `gear_grind`,
  `backfire_int/ext`, `wheel`, `wind`, `skid_int/ext` as RSF's. Played: engine (rpms 0-20000, throttle), transmission
  (R2 only), gear, wheel, wind, turbo (Yaris: 3 one-shot instruments on `boost`), backfire (empty in both). Not played,
  no role in the table: `limiter`, `tractioncontrol_int/ext`, `horn`, `door`, `bodywork`; `gear_grind` and the skids are
  empty. No `blowoff` or `ignition` event (AC's turbo carries `bov`, `bov_decay`).
- Parameters (`Params::by_name`, additive: no RSF bank has them): `speed` is `wheel_speed` (each wheel's on the wheel
  event), `drivetrain_speed` the transmission's `wheel_speed`. Left unset, so their instruments play at their
  defaults: `air_pressure` (wind, 0.8-1.5), `bov`, `bov_decay`, `decay`, `inflation`, `suspension_damage`,
  `susp_travel_speed`.
- Render (`rbr-sound` on `drive-tanner-corolla` 25 s, Fiesta R2 pack physics, `--car-bank`, solo `fmod`, inside,
  `/tmp/acs/`, not kept): firing line at 7000 rpm 240.0 Hz (R2), 233.5 (Yaris), 239.5 (RSF 208 R2), expected 233; spectral
  centroid against rpm r 0.81, 0.73, 0.56; peak 0.81, no clipping, same silent stretch (engine stopped) in all three.
  Byte-identical: the RSF 208 R2 bank and the retail NGP sound on the same drive before and after.
- Not checked: by ear; level against other cars (`LOUDNESS` trims it: 1.04/1.65 in-car/outside for the R2); the turbo
  one-shots and the Yaris `gear` events; the groups' faders.

## Default engine banks (loop banks on the FMOD path, ours, redone 2026-12-28)

Every pack, spec or RSF car without a bank plays loops of its kind of engine, install or not: 37 of the 102 cars of a full RSF install
with its community banks, all of them without. Eleven kinds (`rbr_sound::default_bank::EngineType`), picked by the cylinders and the boxer
flag of `rbr_engine::class`, the car's turbo (a spec car's from its core: `EngineParams::for_spec`), and a four by its RSF group too:

| Fours | Group | No group |
| --- | --- | --- |
| modern turbo (1.6, direct injection) | WRC 1.6, R5, Rally 1 and 2 | |
| road turbo | R1 to R3, R-GT, Rally 3 to 5 | |
| two-litre turbo | every other | with a turbo |
| road four | R1 to R3, N, A5, A6, Rally 4 and 5 | |
| classic four (carburettors) | 1 to 4, B | before 1987 |
| race four | every other (Super 1600 and 2000, A7, A8) | from 1987 |

The rest: turbo three, turbo flat four, turbo five, race six, crossplane V8. They are built, fitted and played as our cars' loops are
(below), from typical engines of each kind, all guessed: 1000 to 8000 rpm (the fours without a turbo 9000), every 500 to 4000 and every 1000
above, 1.92 s, OGG q5, 10.8 MB in all. The embedded turbo loop and valve supply the turbo sound. The simulated compressor's whistle is filtered out. `--default-bank` forces the
default bank on a bank car and `rbr-sound --no-fmod` plays slot 5's retail sound, both for A/B renders.
- Measured against 140 clips from in the car and outside (never shipped, in `~/rerbr-dev/references/engines`), read as our cars' are: the
  strong orders' mean gap to the clips' median over 3000 to 8000 rpm, dB, the banks of 2026-12-23 (fitted in the car only, by third
  octaves), these, and in brackets the clips' own:

  | | in the car | outside |
  | --- | --- | --- |
  | modern turbo | 2.8, 1.9 (4.0) | 3.0, 2.1 (2.8) |
  | two-litre turbo | 7.2, 2.8 (3.5) | 3.5, 2.2 (2.4) |
  | road turbo | 7.1, 3.5 (2.4) | 4.4, 2.1 (1.3) |
  | race four | 3.8, 2.3 (3.6) | 8.3, 1.7 (2.4) |
  | road four | 4.3, 2.8 (2.8) | 12.8, 2.2 (1.6) |
  | classic four | 6.9, 4.1 (3.6) | 9.2, 2.1 (1.0) |
  | three | 8.6, 3.3 (2.4) | 3.3, 2.5 (2.0) |
  | flat four | 6.1, 3.4 (2.8) | 3.6, 1.7 (2.4) |
  | five | 6.5, 4.5 (3.2) | 1.8, 1.7 (1.7) |
  | six | 5.3, 2.5 (3.3) | 3.7, 1.8 (2.2) |
  | V8 | 4.3, 3.1 (2.7) | 4.7, 2.3 (1.8) |

  The low, middle and high zones are 0.5 to 1.3 dB off, the noise over 250 Hz 1.5 to 4.0. Few clips: the classic four, the flat four
  and the V8 three in the car, the road turbo and the classic four two outside.
- The simulated pulse is some 10 dB short of the firing's fourth harmonic, so these voices also fit the pulse's own shape (`voice.json` `pulse`).
- Over a slow sweep the level ripples 0.4 to 0.75 dB rms (0.4 to 0.8 before).
- A V8's sides share a pipe: apart, order 1 came level with the firing's.
- The cylinder counts of twelve RSF cars that were fours by default are facts in `class.rs` (Audi quattros, BMW M1 and M3 E36,
  Stratos, Exige S, 911 GT3 RS, Vantage, Fiesta Mk VIII R2). The engine model's geometry reads them too.
- The Fiesta R2 plays the road four: the real one has no turbo, though NGP's data flags one (`NO_TURBO`); 1.02's turbo loop, which follows
  the physics, still plays with it.
- Their definitions are `scripts/engine-loops/banks/<kind>/`; rendering them again gives the shipped files byte for byte.
- Not told apart: the two-strokes (Trabant, Wartburg) and the two-cylinder Fiat 126 play a four. Not judged by ear; those of 2026-12-23
  were ("yes better").

## Our cars' engine loops (ours, 2026-12-24)

Our five cars play their own `Engine/` folder (`docs/cars.md` "Sound"), whatever banks are installed (user: "we want to
ship these sounds as our own so no need for rsf's banks anymore on these 2 cars"); an imported sound or `AudioFMOD.ini` still
wins. `rbr_sound::loop_bank` lays the folder out as an in-memory bank like the default ones, one event per view, the on and off
load loops crossfaded over throttle 0.02 to 0.55; `FmodCar::load` takes the folder where it takes a `.bank`, so the launcher,
the viewer and `rbr-sound --car-bank` need nothing else. No turbo event: the Sierra's turbo is 1.02's voices.
- Made in rerbr-cars: `cars/<id>/sound/` (`engine.toml`, `voice.json`), `./car sound <id>`, `cars/<id>/Engine/`, by `scripts/engine-loops`
  (its README has the steps): engine-sim's exhaust pressure from the homologation forms' engine data, then our pipes, induction, valve gear
  and what the air and the body do. Each car's `sources.md` says what is guessed and lists its recordings. 1000 rpm to the limiter every 500, 2 MB
  a car.
- The voice is fitted to 3 to 7 onboards and 2 to 6 clips from outside a car (measured only, never shipped), and judged by the same reading of the
  loops played by the mixer (`measure.py`): lines at the half orders, noise between them, three zones, per 1000 rpm, on and off load. Mean gap to
  the clips' median, in brackets the clips' own:

  | dB, in the car / outside | strong orders | low, middle, high | noise 250 Hz to 8 kHz |
  | --- | --- | --- | --- |
  | Golf | 3.5 (2.3) / 3.6 (2.7) | 1.4 (1.2) / 1.5 (1.8) | 2.4 (2.3) / 3.0 (3.5) |
  | A110 | 4.1 (1.9) / 4.3 (2.1) | 1.2 (1.7) / 1.7 (1.6) | 3.2 (2.6) / 2.9 (1.8) |
  | Sierra | 3.7 (2.5) / 2.9 (1.2) | 1.2 (1.6) / 0.9 (0.4) | 3.6 (2.8) / 2.3 (0.9) |
  | 037 | 2.6 (3.1) / 2.5 (2.2) | 1.1 (2.3) / 1.0 (1.6) | 3.1 (3.6) / 3.0 (2.7) |
  | Saxo | 2.8 (2.2) / 3.5 (3.0) | 1.3 (1.4) / 1.9 (1.9) | 2.1 (2.8) / 3.3 (2.8) |

  The first loops of the Golf, the A110 and the Sierra, fitted in the car only, were 4.2 to 6.4, 1.6 to 4.2 and 2.9 to 10 dB off.
- The 037's blower: lines at 2.073 orders and its multiples stand between the engine's in four cars' recordings: rotors of two lobes at 1.0365 turns
  a crank turn (no source gives the pulleys). The strongest is order 4.15, 20 dB under the whole in the car. It is in the loops.
- Gear whine is the game's (`car.rs`), so the loops leave out what the recordings have of it: the Saxo's straight-cut gears are there, not here.
- Loops cross over in step: each holds whole engine cycles from the crank angle its neighbours start at (`build.py` `aligned`),
  and the mixer starts a silent one where the crank stands in the loudest playing (`mixer::voices::in_step`, our loops only; RSF
  banks render as before). A loop's own wander is kept over 3 Hz (`wander_hz`): with the slower part a loop strayed 19 degrees rms of
  the crank at 7000 rpm (5 now), and two neighbours dipped by up to 2.3 dB between them. With `loop_bank`'s `CROSSING` at 1.5 the level's
  ripple over a slow sweep is 0.1 to 0.4 dB rms (0.3 to 0.8 before).
- A loop's ends: the codec rounds each for itself, a step only 19 dB under the loop at worst, so `loop_bank::join` spreads it over 10 ms.
  `Wave::decode_ogg` cuts a stream to its real length: lewton trims the last packet only and left up to 448 samples of the encoder's filler,
  a faint gap once a loop.
- Loudness: brought to the banks' own by `fmod_loudness` ("FMOD cars"), so the loops' files need no level of their own.
- Open: the noise in the car is the recordings', road and wind over 250 Hz with it, which the game plays too; under 2500 rpm no recording held an
  engine long enough, so the voice there is what it is above. Not judged by ear.

## Listening page (ours, 2026-12-13, branch `sound/listening-page`)

`scripts/sound-listen.sh` dumps 1.02's `audio.dat` voices and ours to `$RBR_DEV/sound-listen` (`rbr-sound` example `listen`:
`CarBank::install_only` and `CarBank::embedded`; WAVs, not in git) and serves a page on 127.0.0.1:8765 (`--port`; `--host ADDR` for another PC, no login): each voice's
samples to play from both sets, measured level (RMS, loudest 50 ms, peak), length, centroid, dominant pitch and octave bands, a
flag where ours is far from 1.02's, and a comment from `scripts/sound-listen-notes.tsv` with a status (not right yet, weak,
kept by ear, not judged). The statuses are this note's verdicts and the measurements, nobody's ears beyond the dated ones. A voice
both banks play the same (verge, water, knocks, glass, co-driver, tarmac squeal) is listed as ours only. The engine is
1.02's `.eng` against each default bank over a sweep and a lift, in the car and outside, through the real mixer (no turbo, whine
or tyres). `--redump` after a sound changes.
- The user's labels (2026-12-13): each voice, and each default engine bank, takes perfect (replace the sound for everyone), ok (not
  yet) or bad (needs a new sound), saved to `labels.json` beside the dump through the server (`POST /label`, JSON only) with a hash
  of the sound it was given for; a label on a sound that changed since shows dashed and counts as none. `--report` lists them.
- Measured, not heard: not right yet: fire (centroid 718 Hz against 1.02's 135), siren (587 Hz tone against 1204 and 903), squeaks
  (20 dB more at 1 kHz than the chirps), start beep (993 Hz against 653, 4.8 dB under); weaker: gears, driveshafts, dog rings
  and pops (ring 0.06-0.11 s against 0.02-0.05), snow roll (334 Hz against 189), stones (5.0 kHz against 3.8), grunts (0.36 s,
  0.6 kHz against 0.95 s, 1.5 kHz), birds, bird hit, off-road knocks (2.6 dB under by RMS); the default engine banks sit 4 dB under
  the `.eng` by RMS and darker (156-292 Hz against 419). Everything else is within the flags' limits or has no 1.02 counterpart.

## Ours for everyone: the voices labelled perfect (2026-12-13)

The user's labels on the listening page (37 perfect, 2 ok, 17 bad, 12 not labelled yet) once selected which
voices replaced 1.02's in play. All surviving embedded effects play since 2026-12-29. The labels still record the
listening verdicts.
- Ours too since 2026-12-29, measured against recordings (`references/world`: `heli.py`, `bov.py`; nothing of them ships):
  - Helicopter: five over rallies beat at 17-22 Hz, 0.1-0.4 deep, most of the energy at 250 Hz to 1 kHz. Ours beats at 17.8 Hz
    with that balance; 1.02's at 13 Hz with silence between the blows (1.1 deep).
  - Blow-off: nine real valves heard outside last 60-250 ms within 6 dB of their top and 90-330 ms more to -12 dB, with 2 and
    4 kHz loudest (-4 dB each), 8 kHz -8, 16 kHz -20. Three takes at that tone and decay, in turn; 1.02's is right in length but
    10 dB too bright, our last take 1.6 s and brighter still. It falls off with distance as the exhaust does: at 1.02's 2 to 40 m
    neither rose over the car at all from the chase camera; now 5-7 dB in the top octave on a Sierra, 1-4 dB on a Fabia Rally2.
    In the car it stays unheard, as in 17 onboards of turbo cars: no whistle, valve or flutter there tells them from the 10
    without a turbo, so the cabin keeps its turbo level.
- Labelled bad and not in 1.02, removed (2026-12-13, user: "first of the bad ones, that aren't in the original, just remove
  them"): puddle splashes (with the gush that ducked the swish and hiss under them), body scrape (the loop; its impacts and the
  body slide's gravel loop stay), windscreen splats (with the glass model's `splatted` queue) and the `Mud` extra (with
  `cues::ground`, `Context::mud` and `rbr_render::sound::mud`). Their files, rows and listening-page entries went too, so no
  bank plays them. The wipers' glass strokes stay: 1.02 has wipers.

## Open

- Which resampler mode 2 is. (The mixer: the plain DX one, the EAX one with `UseEAX` and without `UseSoftwareAudio`, both off by
  default; the app's start, 0x44a3d0.)
- Whether 1.02 on current Windows takes the tyres' software path.
- The sound limit's count: 9 against the live list's 11.
- HUD countdown against the gameplay start; why a `--boot` drive starts below 0.
- What writes the splash (`+0x98`); water against the floor through deep fords (the swish at full depth stands in); ignition, dog rings, cooler and `EngineNoise p[5]`/`p[7]` never seen live.
- `E31Speech +0x95` as the idle flag (inferred).
- Wine's constant-power 3D panning against 2D speech.
- FMOD: region end rule, the async flag (INST byte 28), the playlist modes, parameter defaults, 3D attributes, an A/B against NGP.
