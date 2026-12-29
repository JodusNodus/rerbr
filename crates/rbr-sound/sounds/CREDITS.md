# Sound credits

ReRBR embeds the driving effects and co-driver, along with default engines (`sounds/engines/`, OGG Vorbis,
built by `scripts/engine-loops`). Cars can also supply engine recordings or an FMOD bank.
The service park uses the ElevenLabs dog ring strikes with the driveshaft,
blow-off, wind and cooling fan recordings (`mechanical.rs` and `menu.rs`). Only rally school speech comes
from the player's `audio.dat` in the game.

All WAVs
are mono 16-bit PCM at 44100 Hz, made from the Freesound HQ previews (128 kbit/s MP3; the originals need a login),
synthesised (seeded NumPy, no source recording) or cut from the ElevenLabs takes.

| File | Source | Author | Licence | Edits |
|---|---|---|---|---|
| `wiper_dry1.wav`, `wiper_dry2.wav` | [Car wipers scrape on dry glass.wav](https://freesound.org/people/tosha73/sounds/547356/) | tosha73 | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | The strokes at 21.075-21.525 s and 22.095-22.545 s, mixed to mono, 80 Hz high-pass, 5 ms fade in, 120 ms fade out, the loudest 50 ms at -15 and -18 dBFS. |
| `rain_light.wav` | [Light Rain inside a car, driver seat](https://freesound.org/people/leocb/sounds/849916/) | leocb | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | 20.0-23.25 s, mixed to mono, 60 Hz high-pass, looped with a 250 ms crossfade, -22 dBFS RMS. |
| `rain_heavy.wav` | [Rain on the roof of car inside 5](https://freesound.org/people/Cinetony/sounds/672703/) | Cinetony | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | 40.0-43.05 s, mixed to mono, 60 Hz high-pass, looped with a 250 ms crossfade, -24.7 dBFS RMS (peak-limited at -0.1 dBFS). |
| `thud1.wav` to `thud8.wav` | [Bashing, Car Interior, Singles, A.wav](https://freesound.org/people/InspectorJ/sounds/273515/) | InspectorJ (www.jshaw.co.uk) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | The bump stops' knocks (`suspension.rs`), soft to hard: the bashes on a car's interior at 4.41 and 9.11 s (soft), 6.14 and 7.19 s (middle), 0.22, 1.18, 2.10 and 3.25 s (hard), each from 10 ms before to 120 ms after, mixed to mono, 35 Hz high-pass, 3 ms fade in, 100 ms fade out, peak at -1 dBFS. |
| `crash/*.wav` (8 knocks, 8 blows, 6 crumples, 5 debris) | [Junkyard Foley and FX Percs 209](https://freesound.org/people/CVLTIV8R/sounds/805921/); [Scrap metal dropping / crashing](https://freesound.org/people/SamsterBirdies/sounds/587443/); [Bashing, Car Interior, Singles, A.wav](https://freesound.org/people/InspectorJ/sounds/273515/); [Small Plastic Break Sounds SFX.wav](https://freesound.org/people/knoptop/sounds/504585/); [Car Crash (with Glass)](https://freesound.org/people/magnuswaker/sounds/592388/); [ZXAudiocraft - Glass - Break 017.wav](https://freesound.org/people/zxaudiocraft/sounds/521340/); [Car windshield crack](https://freesound.org/people/Sanderboah/sounds/806423/); [Falling scrap metal](https://freesound.org/people/13FPansk%C3%A1_Tolar_David/sounds/378670/) | CVLTIV8R; SamsterBirdies; InspectorJ (www.jshaw.co.uk); knoptop; magnuswaker; zxaudiocraft; Sanderboah; 13FPanská_Tolar_David | InspectorJ's [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), the others' [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | A crash's layers (`impact.rs`), cut, laid over each other, equalised and shaped by `scripts/make-crash-set.py`, whose tables name each cut's source and second. |
| `skid_tarmac.wav` | [Chrysler LHS tire squeal 04 (04-25-2009).wav](https://freesound.org/people/audible-edge/sounds/71739/) | audible-edge | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | The tyres' skid loop on tarmac (`tyre.rs`): a 1996 Chrysler LHS circling the microphone with its tyres squealing, 3.0-9.0 s, 150 Hz high-pass, the level flattened (250 ms RMS), -12 dBFS RMS, peaks soft-limited (1.8 % of samples); the mixer makes the seam. |
| Built-in co-driver clips (`crates/rbr-sound/sounds/codriver/sounds/kokoro-daniel/`, OGG, zipped into the launcher by `build.rs` and installed like a downloaded pack on first run) | [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M), voice bm_daniel | hexgrad | [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) | The default co-driver (`notes/sound.md` "Custom co-driver"): text-to-speech rendered offline by `scripts/codriver-tts/build_pack.py` from `scripts/codriver-tts/calls.tsv` (no punctuation, speed 1.45, the end-of-word creak faded, pitch +7 %, 4:1 compression, 300 Hz-3.4 kHz band, -16 dBFS RMS); each clip checked by Whisper transcription, not by ear. The model and tools are dev tools, never shipped. |
| `hrtf/sadie-ku100.bin` | [SADIE II Database](https://www.york.ac.uk/sadie-project/database.html), subject D1 (Neumann KU 100 dummy head), `D1_48K_24bit_256tap_FIR_SOFA.sofa` ([Zenodo](https://doi.org/10.5281/zenodo.12092466)) | AudioLab, University of York, Copyright 2018 | [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) | The headphone mode's filters (`mixer/stage.rs`): 1195 of its 8802 directions, cut to 128 samples from the first arrival, scaled together, by `scripts/make-hrtf.py`. Paper: Armstrong et al. 2018, [10.3390/app8112029](https://doi.org/10.3390/app8112029). |
| `engines/<kind>/*.ogg` (11 kinds x 44 loops, the fours without a turbo 48) | [engine-sim-community-ultimate](https://github.com/kadaxo/engine-sim-community-ultimate) @ `86d84c3`, a fork of [engine-sim](https://github.com/ange-yaghi/engine-sim) | kadaxo; Ange Yaghi | MIT | The default engine banks (`default_bank.rs`), made as our cars' engines below, from typical engines of each kind. 10.8 MB in all. |
| `Engine/*.ogg` of our own cars' packs (64 loops a car, not in this folder) | [engine-sim-community-ultimate](https://github.com/kadaxo/engine-sim-community-ultimate) @ `86d84c3`, a fork of [engine-sim](https://github.com/ange-yaghi/engine-sim) | kadaxo; Ange Yaghi | MIT | Our cars' engines (`loop_bank.rs`): the pressure in the exhaust rendered offline by MIT software from our engine scripts, everything after it ours (`scripts/engine-loops`). None of its impulse responses and no recording is in them. 2.0 MB a car. The generator is a dev tool, never shipped. |

## ElevenLabs set (`sounds/elevenlabs/`)

ElevenLabs Sound Effects, generated 2026-12-07 (later ones by their date) from the prompts below (`PROMPTS.md` of the source folder,
kept outside the repo). Licence: ElevenLabs' paid plans, commercial use included (all takes were made on one, the user
confirmed on 2026-12-28; a free plan's could not ship). Built by
`scripts/make-elevenlabs-set.py` from the 48 kHz stereo takes, mixed to mono, one row per file in
`scripts/elevenlabs-set.tsv` (cut, filters, playback rate, fades, loop crossfade, level, and the tone balance and
decay of the 1.02 voice it stands in for, as measured band shares and times); `notes/sound.md` "Disc-less ElevenLabs
set" lists the voices. `scripts/elevenlabs-candidates.tsv` builds candidates that are not embedded (the
tarmac squeal, the splashes, the scrape, the knocks, the in-car rain and the wipers; for listening only).

| Files | Take | Prompt |
|---|---|---|
| `roll_gravel.wav` | `roll_gravel_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `rolling gravel.wav`). |
| `skid_gravel.wav` | `skid_gravel_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `skidding gravel.wav`). |
| `rumble.wav` | `roll_gravel_01.wav` | 41, a later stretch (6.8-9.4 s) at the tone of 1.02's underbody rumble. |
| `wetness.wav` | `wet_road_01.wav` | 61: Car tyres on a wet road at steady speed heard from beside the wheel: a constant hissing spray. |
| `roll_tarmac.wav` | `roll_tarmac_cabin_01.wav` | 40: Tyres rolling on smooth tarmac heard from inside a closed car: a steady even road hum. |
| `roll_snow.wav` | `roll_snow_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `rolling snow.wav`). |
| `skid_snow.wav` | `skid_snow_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `skidding snow.wav`). |
| `wind.wav` | `outside_wind_01.wav` | 30: Steady wind across open fields and trees, heard outdoors, constant level, no strong gusts. |
| `helicopter.wav` | `helicopter_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `helicopter_#2-….wav`). |
| `fire.wav` (the engine fire) | `fire_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `big_loud_fire_close__#4-….wav`). |
| `wiper_motor.wav`, `wiper_wet1.wav`, `wiper_wet2.wav` (every install, `data::GlassBank`) | `wipers_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `windscreen_wipers_Wi_#1-….wav`). |
| `transmission.wav` | `transmission_whine_01.wav` | 16: The pure mechanical whine of a straight-cut racing gearbox at one steady speed, steady pitch and level. |
| `turbo.wav` | `turbo_whistle_01.wav` | 17: A turbocharger spinning at constant boost: a steady high whistle and airy whoosh, constant pitch. |
| `cooler.wav` | `steam_01.wav` | 57: A damaged car radiator venting steam: a steady hot hiss with small spits. |
| `grass.wav` (every install) | `grass_01.wav` | 63: Car tyres rolling steadily over long dry grass: a constant soft swishing. |
| `brush.wav` (every install) | `brush_01.wav` | 23: A car body pushing steadily through dense low bushes and grass: continuous swishing and rustling. |
| `ignition.wav` | `starter_01.wav` | 25: A car starter motor cranking for one second, then stopping. No engine catching. |
| `blow_off1.wav`, `blow_off2.wav`, `blow_off3.wav` | `blow_off_03.wav`, `blow_off_04.wav`, `blow_off_06.wav` | 2026-12-29: Turbo dump valve of a rally car heard from a few metres outside the car: one short sharp pshh of released air as the throttle snaps shut, an instant hard start, airy and mid-toned rather than thin, dying away within half a second. Dry, close, no engine, no music, no voices. |
| `bird_hit.wav` | `bird_hit_01.wav` | 29: A small bird hitting a car windscreen: one soft feathery thump. |
| `gear1.wav`, `gear2.wav`, `gear3.wav` | `gear_shift_01.wav` | 12: A sequential rally gearbox engaging the next gear: one hard short mechanical clack. |
| `driveshaft1.wav` to `driveshaft13.wav` | `drivetrain_clunk_01.wav` | 13: A car's driveshaft and differential taking up slack under sudden load: one dull heavy metallic clunk. |
| `dogring1.wav` to `dogring8.wav` | `dog_ring_01.wav` | 14: A heavy steel bolt dropped onto a steel plate, one hard metallic clank with a short ring. |
| `epop1.wav` to `epop11.wav`, `pop1.wav` to `pop11.wav` | `misfire_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `Misfire_pops_bang_#4-….wav`). Its bang's attack. |
| `bang1.wav` to `bang6.wav` | `misfire_02.wav` | the same take, its bang. |
| `squeak1.wav` to `squeak18.wav` | `suspension_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `car suspension.wav`). |
| `grus01.wav` to `grus20.wav` | `stone_spray_01.wav` | 2: Pouring a handful of gravel quickly onto a metal tray, a short rattling burst, close. |
| `grus_inside01.wav` to `grus_inside20.wav` | `cabin_stones_02.wav` | the user's own prompt, text not recorded (2026-12-14 take, downloaded as `inside_the_car_Grave_#3-….wav`). |
| `ranged01.wav` to `ranged04.wav`, `ranged06.wav`, `offroad2.wav`, `offroad4.wav` to `offroad6.wav` | `light_knock_01.wav` | 51: A light knock on a car's plastic bumper: one small hollow tap-thud. |
| `ranged05.wav`, `ranged08.wav`, `ranged14.wav`, `offroad1.wav`, `offroad3.wav`, `offroad7.wav` | `underbody_hit_01.wav` | 4: A car's metal underbody sump guard hitting the ground after a jump: one heavy dull metallic thud. |
| `ranged07.wav`, `ranged11.wav`, `ranged17.wav` | `barrier_hit_01.wav` | 48: A car body glancing off a steel guardrail: one loud hollow metallic bang with a rattling ring. No scrape. |
| `ranged09.wav`, `ranged12.wav`, `ranged15.wav`, `ranged19.wav` | `rock_hit_01.wav` | 46: A car's wheel and suspension striking a large rock: one hard sharp crack-bang with a metallic ring. |
| `ranged10.wav`, `ranged13.wav`, `ranged16.wav`, `ranged18.wav`, `ranged20.wav` | `heavy_impact_01.wav` | 3: A heavy car body hitting a bank at speed, a deep thump with crumpling metal (earlier wording). |
| `bird1.wav` to `bird7.wav` | `bird_call_01.wav` | 28: One small songbird singing a short clear phrase in a forest, a few metres away. |

## Extras (`sounds/extras/`)

The sounds 1.02 has no voice for (`extras.rs`, played by the cues, `cues/`), in our set only. ElevenLabs Sound Effects
takes as the set above (same date, same licence), built by `scripts/make-elevenlabs-set.py` from
`scripts/elevenlabs-extras.tsv` (cut, high-pass, fades, loop crossfade, level) into mono 16-bit 44.1 kHz.

| File | Take (cut) | Prompt |
|---|---|---|
| `extras/cabin_rattle.wav` | `cabin_rattle_01.wav` (6-12 s, loop) | 64: The inside of a stripped rally car vibrating on a rough gravel road: steady rattles of the cage and dashboard. |
| `extras/cabin_wind.wav` | `cabin_wind_01.wav` (1.4-6.4 s, loop) | 6: Steady wind noise inside a closed car at speed: an even low rumble with a soft broadband hiss, constant level. |
| `extras/outside_rain.wav` | `outside_rain_01.wav` (0.4-8.4 s, loop) | 31: Steady light rain falling on a forest and a tarmac road, heard outdoors, constant level. |
| `extras/forest.wav` | `forest_ambience_01.wav` (0.4-14.4 s, loop) | 27: A calm pine forest in the morning: soft distant birdsong, gentle breeze, even level. |
| `extras/spectators.wav` | `spectators_01.wav` (0.4-7.4 s, loop) | 11: A small group of spectators in a forest by a road, cheering, whooping and clapping. No car, no engine. |
| `extras/rim_tarmac.wav` | `rim_tarmac_01.wav` (1.0-6.0 s, loop) | 55: A bare metal wheel rim grinding along asphalt at steady speed: a constant harsh metallic grinding. |
| `extras/loose_panel1.wav`, `extras/loose_panel2.wav`, `extras/loose_panel3.wav`, `extras/loose_panel4.wav`, `extras/loose_panel5.wav`, `extras/loose_panel6.wav` | `loose_bodywork_01.wav` (six knocks of 0.18-0.31 s, from 0.28, 1.73, 3.33, 4.18, 5.50 and 7.69 s) | 56: A loose car bumper and panels rattling and buzzing steadily while driving on a rough road. |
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
| `extras/grind_dog.wav` | `dog_grind_01.wav` (0.0-3.7 s, loop) | 2026-12-29: Straight-cut race gearbox grinding, hardened steel dog teeth clattering and ratcheting against each other, harsh irregular metallic rattle, heavy cast housing resonance, close-mic, dry, no engine. Its tone is moved 65 % of the way to the band shares measured on RSF's `Shifter_Error.wav`. |
| `extras/grind_synchro.wav` | `synchro_grind_05.wav` (0.0-2.7 s, loop) | 2026-12-29: Loud car gears grinding, constant harsh crunching rasp of steel teeth, no pauses, close-mic. Its tone is moved 65 % of the way to the band shares measured on RSF's `Shifter_Error.wav`. |
| `extras/bite_dog1.wav`, `extras/bite_dog2.wav` | `dog_bite_02.wav` (0.0-0.28 s), `dog_bite_03.wav` (0.052-0.36 s) | 2026-12-29: Single heavy steel gear dog clash, hard metallic knock followed at once by a lighter tooth tap, solid cast housing thud, very short, close-mic, dry |
| `extras/bite_synchro1.wav`, `extras/bite_synchro2.wav`, `extras/bite_synchro3.wav`, `extras/bite_synchro4.wav` | `synchro_bite_01.wav` to `synchro_bite_04.wav` (0.10-0.14 s each) | 2026-12-29: Short sharp gear crunch, steel gear teeth catching and slipping twice, crisp gritty metallic crunch, very short, close-mic, dry |
