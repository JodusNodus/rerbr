# Sound credits

Recordings embedded in `rbr-sound` (`data.rs`, `include_bytes!`) for the water sounds (`tyre::Water`), the
windscreen's wipers, splats and in-car rain (`data::GlassBank`), the bump stops' knocks (`suspension.rs`), the body's
scrape (`impact.rs`), the tyres' squeal on tarmac (`tyre.rs`) and the verge (`verge.rs`, from the ElevenLabs set),
which play install or not; the disc-less fill of the retail voices when `audio.dat` is absent or `RERBR_OUR_SOUNDS=1`
(`data.rs` `without_audio_dat`): the ElevenLabs set (`sounds/elevenlabs/`, below), plus the rumble, the wetness and the off-road rattles
(`scripts/make-contact-sounds.py`) and the siren and the engine fire (`scripts/make-discless-world.py`); and the
default engine banks (`default_bank.rs` `sounds/engines/`, OGG Vorbis, built by `scripts/engine-banks/render.py`).
1.02's co-driver comes from the player's own `audio.dat`, the engine from a default bank or an FMOD bank. All WAVs
are mono 16-bit PCM at 44100 Hz, made from the Freesound HQ previews (128 kbit/s MP3; the originals need a login),
synthesised (seeded NumPy, no source recording) or cut from the ElevenLabs takes.

| File | Source | Author | Licence | Edits |
|---|---|---|---|---|
| `splash1.wav`, `splash2.wav`, `splash3.wav` | [VW Golf GTI Water Skid (Zoom H2n M&S).wav](https://freesound.org/people/EverydaySounds/sounds/268625/) | EverydaySounds | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The car's three runs through water (4.36-5.70 s, 16.62-17.95 s, 30.76-31.90 s), mixed to mono, 40 Hz high-pass, 15 ms fade in, 250 ms fade out, the loudest 0.3 s at -14 dBFS RMS. |
| `wet_road.wav` | [Passing Car (Wet road)](https://freesound.org/people/Breviceps/sounds/462862/) | Breviceps | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The pass's peak (2.0-2.8 s, about 100 km/h), mixed to mono, 40 Hz high-pass, the level flattened (50 ms RMS), looped with a 100 ms crossfade, -12 dBFS RMS. |
| `wiper_wet1.wav`, `wiper_wet2.wav`, `wiper_motor.wav` | [Car wipers](https://freesound.org/people/domenicodr/sounds/607129/) | domenicodr | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | In-car wipers (tagged rain): the strokes at 2.495-2.945 s (turning at the top) and 3.190-3.640 s (setting out), 80 Hz high-pass, 5 ms fade in, 120 ms fade out, the loudest 50 ms at -15 and -18 dBFS; the motor from the gaps between strokes (2.80-3.19, 3.50-3.86, 4.16-4.54, 4.85-5.21 s) joined with 40 ms crossfades, 150 Hz high-pass, 3 kHz low-pass, looped with an 80 ms crossfade, -24 dBFS RMS. All mixed to mono. |
| `wiper_dry1.wav`, `wiper_dry2.wav` | [Car wipers scrape on dry glass.wav](https://freesound.org/people/tosha73/sounds/547356/) | tosha73 | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | The strokes at 21.075-21.525 s and 22.095-22.545 s, mixed to mono, 80 Hz high-pass, 5 ms fade in, 120 ms fade out, the loudest 50 ms at -15 and -18 dBFS. |
| `rain_light.wav` | [Light Rain inside a car, driver seat](https://freesound.org/people/leocb/sounds/849916/) | leocb | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | 20.0-23.25 s, mixed to mono, 60 Hz high-pass, looped with a 250 ms crossfade, -22 dBFS RMS. |
| `rain_heavy.wav` | [Rain on the roof of car inside 5](https://freesound.org/people/Cinetony/sounds/672703/) | Cinetony | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | 40.0-43.05 s, mixed to mono, 60 Hz high-pass, looped with a 250 ms crossfade, -24.7 dBFS RMS (peak-limited at -0.1 dBFS). |
| `glass_splat1.wav`, `glass_splat2.wav`, `glass_splat3.wav` | [agua contra el auto.wav](https://freesound.org/people/Mirandat7/sounds/614993/) | Mirandat7 | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The three buckets of water hitting the car (1.86-2.41 s, 7.70-8.25 s, 10.57-11.12 s), mixed to mono, 60 Hz high-pass, 5 ms fade in, 200 ms fade out, the loudest 0.1 s at -16 dBFS. |
| `thud1.wav` to `thud8.wav` | [Bashing, Car Interior, Singles, A.wav](https://freesound.org/people/InspectorJ/sounds/273515/) | InspectorJ (www.jshaw.co.uk) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | The bump stops' knocks (`suspension.rs`), soft to hard: the bashes on a car's interior at 4.41 and 9.11 s (soft), 6.14 and 7.19 s (middle), 0.22, 1.18, 2.10 and 3.25 s (hard), each from 10 ms before to 120 ms after, mixed to mono, 35 Hz high-pass, 3 ms fade in, 100 ms fade out, peak at -1 dBFS. |
| `scrape.wav` | [Metal Tool Drag1.aif](https://freesound.org/people/timgormly/sounds/170962/) | timgormly | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | The body scraping the road (`impact.rs`): a metal tool dragged over a concrete floor, 2.15-4.15 s, the steadiest stretch, mixed to mono, 60 Hz high-pass, the level flattened (100 ms RMS), looped with a 100 ms crossfade, -14 dBFS RMS, peaks soft-limited (0.05 % of samples). |
| `skid_tarmac.wav` | [Chrysler LHS tire squeal 04 (04-25-2009).wav](https://freesound.org/people/audible-edge/sounds/71739/) | audible-edge | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The tyres' skid loop on tarmac (`tyre.rs`): a 1996 Chrysler LHS circling the microphone with its tyres squealing, 3.0-9.0 s, 150 Hz high-pass, the level flattened (250 ms RMS), -12 dBFS RMS, peaks soft-limited (1.8 % of samples); the mixer makes the seam. |
| `rumble.wav` | synthesised by `scripts/make-contact-sounds.py` (no source recording) | - | - | The disc-less underbody rumble (`tyre.rs`): shaped noise (flat low end, a hump at 580 Hz, cut above 850 Hz) with a slow road-undulation wobble, looped with a 300 ms crossfade, -10 dBFS RMS (retail `Rumble` -9.5). |
| `wetness.wav` | [Cars and trucks passing by on a wet road](https://freesound.org/people/klau78/sounds/648786/) | klau78 | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The disc-less wetness loop (`tyre.rs`, `TIRE::SURFACES SkidWater`): the wash of tyres on a wet road at a pass peak, 78.0-80.0 s, mixed to mono, 200 Hz high-pass, HF darkened above 600 Hz (-6 dB), the level flattened (500 ms RMS), looped with a 200 ms crossfade, -9.5 dBFS RMS (retail `SkidWater` -9.1). |
| `offroad1.wav`, `offroad2.wav`, `offroad3.wav` | [Car driving in exterior, Toyota Landcruiser 4x4, motor, dirt road, gravel, puddle mud, offroad, microphone outside the window](https://freesound.org/people/felix.blume/sounds/668552/) | felix.blume | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The disc-less off-road rattles (`tyre.rs`): body thuds and a mid rattle over dirt (468.64 s, 630.35 s, 144.54 s), 150 Hz high-pass, 3 ms fade in, 120-150 ms fade out, each at -14 dBFS RMS (retail `Offroad1-7` mean -14.2). |
| `offroad4.wav`, `offroad5.wav` | [Footsteps with sneakers going down on rocks gravel and pebbles in the desert](https://freesound.org/people/felix.blume/sounds/705741/) | felix.blume | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The disc-less off-road rattles (`tyre.rs`): gravel crunches underfoot (54.75 s, 45.86 s), 300 Hz high-pass, 3 ms fade in, 120 ms fade out, each at -14 dBFS RMS. |
| `offroad6.wav` | [Gravel impact 2](https://freesound.org/people/jorickhoofd/sounds/169556/) | jorickhoofd | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | The disc-less off-road rattles (`tyre.rs`): a gravel impact with body (0.05-0.50 s), 150 Hz high-pass, 3 ms fade in, 150 ms fade out, -14 dBFS RMS. |
| `offroad7.wav` | [auto rattly bumpy road 50k F](https://freesound.org/people/kyles/sounds/51762/) | kyles | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The disc-less off-road rattles (`tyre.rs`): a low thump of a bumpy road (79.59 s), 150 Hz high-pass, 3 ms fade in, 150 ms fade out, -14 dBFS RMS. |
| Built-in co-driver clips (`crates/rbr-sound/sounds/codriver/sounds/kokoro-daniel/`, OGG, zipped into the launcher by `build.rs` and installed like a downloaded pack on first run) | [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M), voice bm_daniel | hexgrad | [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) | The default co-driver (`notes/sound.md` "Custom co-driver"): text-to-speech rendered offline by `scripts/codriver-tts/build_pack.py` from `scripts/codriver-tts/calls.tsv` (no punctuation, speed 1.45, the end-of-word creak faded, pitch +7 %, 4:1 compression, 300 Hz-3.4 kHz band, -16 dBFS RMS); each clip checked by Whisper transcription, not by ear. The model and tools are dev tools, never shipped. |
| `siren.wav` | [Electronic Siren "Large Fire" (Alternating)](https://freesound.org/people/El_Has/sounds/723542/) | El_Has | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The siren loop (`world.rs`): 5.0-6.19 s of the alternating siren, mixed to mono, the level flattened (100 ms RMS), looped with a 100 ms crossfade, -12.4 dBFS RMS. |
| `fire.wav` | [bonfire flames sizzling](https://freesound.org/people/florianreichelt/sounds/563764/) | florianreichelt | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The engine fire (`exhaust.rs`): 10.0-12.30 s, mixed to mono, 1400 Hz low-pass, transients kept under 12 dB of crest, the level flattened (100 ms RMS), looped with a 250 ms crossfade, -10.4 dBFS RMS. |
| `engines/<type>/<rpm>.ogg` (5 types x 17 loops) | [enginesound](https://github.com/DasEtwas/enginesound) @ `e5fcca5` (1.5.3), configs `scripts/engine-banks/*.esc` derived from its MIT examples | DasEtwas | [MIT](https://github.com/DasEtwas/enginesound/blob/master/LICENSE) | The default engine banks (`default_bank.rs`, played through the FMOD path): steady-rpm loops rendered offline by MIT software from our configs (no third-party recordings), i4/boxer4 from upstream `example4.esc` (boxer: exhaust runners x2.3 on cylinders 3+4), i5 from `example5.esc`, i6 from `example5.esc` plus a sixth cylinder, v8 from `example4.esc`'s cylinders cycled to 8 with even crank offsets; 2.0 s seamless loops every 500 rpm (1000-9000), 44.1 kHz mono, each loop -16 dBFS RMS, OGG Vorbis `-q:a 4`, 1.82 MB total. The generator is a dev tool, never shipped. |

## ElevenLabs set (`sounds/elevenlabs/`)

ElevenLabs Sound Effects, generated 2026-12-07 by the user from the prompts below (`PROMPTS.md` of the source folder,
kept outside the repo). Licence: **pending**, the user has not confirmed whether a paid plan was used (paid plans
include commercial rights; free-plan takes must be regenerated before shipping). Built by
`scripts/make-elevenlabs-set.py` from the 48 kHz stereo takes, mixed to mono, one row per file in
`scripts/elevenlabs-set.tsv` (cut, filters, playback rate, fades, loop crossfade, level); `notes/sound.md` "Disc-less
ElevenLabs set" lists the voices. `scripts/elevenlabs-candidates.tsv` builds candidates that are not embedded (the
tarmac squeal, the splashes, the scrape, the knocks, the in-car rain and the wipers; for listening only).

| Files | Take | Prompt |
|---|---|---|
| `roll_gravel.wav` | `roll_gravel_01.wav` | 41: Car tyres rolling steadily over loose gravel heard from beside the wheel: constant crunching. |
| `skid_gravel.wav` | `skid_gravel_01.wav` | 43: user's own prompt ("Constant gravel rubber ..."), text not recorded (take 02, raking loose gravel, not used). |
| `roll_tarmac.wav` | `roll_tarmac_cabin_01.wav` | 40: Tyres rolling on smooth tarmac heard from inside a closed car: a steady even road hum. |
| `roll_snow.wav`, `skid_snow.wav` | `roll_snow_01.wav` | 44: Car tyres rolling on packed snow: a soft steady crunch and squeak, constant level. |
| `wind.wav` | `outside_wind_01.wav` | 30: Steady wind across open fields and trees, heard outdoors, constant level, no strong gusts. |
| `helicopter.wav` | `helicopter_01.wav` | 33: A medium helicopter hovering in place about 50 metres away: steady rotor thumps and turbine whine. |
| `transmission.wav` | `transmission_whine_01.wav` | 16: The pure mechanical whine of a straight-cut racing gearbox at one steady speed, steady pitch and level. |
| `turbo.wav` | `turbo_whistle_01.wav` | 17: A turbocharger spinning at constant boost: a steady high whistle and airy whoosh, constant pitch. |
| `cooler.wav` | `steam_01.wav` | 57: A damaged car radiator venting steam: a steady hot hiss with small spits. |
| `grass.wav` (every install) | `grass_01.wav` | 63: Car tyres rolling steadily over long dry grass: a constant soft swishing. |
| `brush.wav` (every install) | `brush_01.wav` | 23: A car body pushing steadily through dense low bushes and grass: continuous swishing and rustling. |
| `branch1.wav` to `branch8.wav` (every install) | `branch_hit_01.wav` | 22: A thick tree branch snapping against a car's metal panel: one sharp wooden crack with a thud. |
| `go.wav` | `countdown_01.wav` | 38: Three short electronic beeps one second apart, then one long higher beep, clean pure tones. |
| `ignition.wav` | `starter_01.wav` | 25: A car starter motor cranking for one second, then stopping. No engine catching. |
| `blow_off.wav` | `blow_off_01.wav` | 10: Pneumatic air release hiss, one second, bright and sharp, like a truck air brake but smaller and faster. |
| `bird_hit.wav` | `bird_hit_01.wav` | 29: A small bird hitting a car windscreen: one soft feathery thump. |
| `gear1.wav`, `gear2.wav`, `gear3.wav` | `gear_shift_01.wav` | 12: A sequential rally gearbox engaging the next gear: one hard short mechanical clack. |
| `driveshaft1.wav` to `driveshaft13.wav` | `drivetrain_clunk_01.wav` | 13: A car's driveshaft and differential taking up slack under sudden load: one dull heavy metallic clunk. |
| `dogring1.wav` to `dogring8.wav` | `dog_ring_01.wav` | 14: A heavy steel bolt dropped onto a steel plate, one hard metallic clank with a short ring. |
| `epop1.wav` to `epop11.wav`, `pop1.wav` to `pop11.wav`, `bang1.wav` to `bang6.wav` | `antilag_pops_01.wav` | 15: Car exhaust backfire popping and crackling, a rapid series of loud sharp pops like small firecrackers. |
| `squeak1.wav` to `squeak18.wav` | `suspension_squeak_01.wav` | 19: A car's suspension bush squeaking once as the body rocks over a bump: one short rubbery creak. |
| `grus01.wav` to `grus20.wav` | `stone_spray_01.wav` | 2: Pouring a handful of gravel quickly onto a metal tray, a short rattling burst, close. |
| `grus_inside01.wav` to `grus_inside20.wav` | `cabin_stones_01.wav` | 65: Gravel hitting the floor and wheel arches of a car heard from inside the cabin: steady muffled pattering. |
| `ranged01.wav` to `ranged06.wav` | `light_knock_01.wav` | 51: A light knock on a car's plastic bumper: one small hollow tap-thud. |
| `ranged07.wav` to `ranged20.wav` | `heavy_impact_01.wav` | 3: A heavy car body hitting a bank at speed, a deep thump with crumpling metal (earlier wording). |
| `bird1.wav` to `bird7.wav` | `bird_call_01.wav` | 28: One small songbird singing a short clear phrase in a forest, a few metres away. |
| `scream1.wav`, `scream2.wav`, `scream3.wav` | `driver_grunt_01.wav` | 39: One short male grunt of effort and surprise on an impact, close, inside a car. |

## Extras (`sounds/extras/`)

The sounds 1.02 has no voice for (`extras.rs`, played by the cues, `cues/`), in our set only. ElevenLabs Sound Effects
takes as the set above (same date, same pending licence), built by `scripts/make-elevenlabs-set.py` from
`scripts/elevenlabs-extras.tsv` (cut, high-pass, fades, loop crossfade, level) into mono 16-bit 44.1 kHz.

| File | Take (cut) | Prompt |
|---|---|---|
| `extras/cabin_rattle.wav` | `cabin_rattle_01.wav` (6-12 s, loop) | 64: The inside of a stripped rally car vibrating on a rough gravel road: steady rattles of the cage and dashboard. |
| `extras/cabin_wind.wav` | `cabin_wind_01.wav` (1.4-6.4 s, loop) | 6: Steady wind noise inside a closed car at speed: an even low rumble with a soft broadband hiss, constant level. |
| `extras/outside_rain.wav` | `outside_rain_01.wav` (0.4-8.4 s, loop) | 31: Steady light rain falling on a forest and a tarmac road, heard outdoors, constant level. |
| `extras/forest.wav` | `forest_ambience_01.wav` (0.4-14.4 s, loop) | 27: A calm pine forest in the morning: soft distant birdsong, gentle breeze, even level. |
| `extras/spectators.wav` | `spectators_01.wav` (0.4-7.4 s, loop) | 11: A small group of spectators in a forest by a road, cheering, whooping and clapping. No car, no engine. |
| `extras/rim_tarmac.wav` | `rim_tarmac_01.wav` (1.0-6.0 s, loop) | 55: A bare metal wheel rim grinding along asphalt at steady speed: a constant harsh metallic grinding. |
| `extras/loose_bodywork.wav` | `loose_bodywork_01.wav` (1.6-6.6 s, loop) | 56: A loose car bumper and panels rattling and buzzing steadily while driving on a rough road. |
| `extras/mud.wav` | `mud_01.wav` (1.6-6.6 s, loop) | 62: Car tyres churning steadily through thick wet mud: a constant sticky squelching. |
| `extras/cooling_fan.wav` | `cooling_fan_01.wav` (5.2-11.2 s, loop) | 26: A car's electric radiator fan running steadily after the engine stops: an even airy whir. |
| `extras/brake_squeal.wav` | `brake_squeal_01.wav` (5.5-8.5 s, loop) | 18: A car's disc brake squealing as it slows to a stop: a single high squeal that holds briefly and fades. |
| `extras/handbrake.wav` | `handbrake_01.wav` (0.22-0.8 s, one-shot) | 5: A hydraulic rally handbrake lever pulled hard and let go inside a car: a firm mechanical clack and a short ratchet click. |
| `extras/glass_hit.wav` | `glass_hit_01.wav` (0.0-0.4 s, one-shot) | 20: A stone hitting a car windscreen: one sharp glass tick with a small ring. |
| `extras/glass_crack.wav` | `glass_crack_01.wav` (0.08-1.6 s, one-shot) | 21: A thick glass pane cracking under pressure, one sharp crack and a splintering spiderweb crackle. |
| `extras/thunder.wav` | `thunder_01.wav` (0.6-7.9 s, one-shot) | 32: Distant thunder: one long low rolling rumble that fades out. |
| `extras/whistle.wav` | `whistle_01.wav` (1.18-2.0 s, one-shot) | 35: One short sharp whistle blast from a marshal, outdoors in a forest. |
| `extras/shutter.wav` | `camera_shutter_01.wav` (0.19-0.6 s, one-shot) | 36: A professional DSLR camera shutter firing a fast burst of four photos. |
| `extras/puncture.wav` | `puncture_01.wav` (4.08-7.0 s, one-shot) | 53: A car tyre bursting: one sharp pop followed by a fast hiss of escaping air. |
| `extras/air_horn.wav` | `air_horn_01.wav` (4.18-6.9 s, one-shot) | 68: A rally fan blowing a handheld gas air horn twice in a forest, at some distance. |
| `extras/cowbells.wav` | `cowbells_01.wav` (3.8-7.8 s, one-shot) | 69: Spectators ringing a few cowbells by a rally road, outdoors, at some distance. |
