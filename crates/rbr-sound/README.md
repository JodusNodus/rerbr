# rbr-sound

ReRBR includes driving effects, a co-driver, default engines and service park sounds. Cars can supply their own
engine loops or a community FMOD bank. Only rally school speech uses the player's `audio.dat` in the game.
See [Gameplay sound](../../notes/sound.md) for the sources and mix.

## Modules (`src/`)

| Module | Contents |
| --- | --- |
| `lib.rs` | `Models` (one step's `Inputs` and `Scene` to commands), `Player` (live drive) |
| `voice.rs` | voice commands |
| `context.rs`, `places.rs` | what the sound hears of the stage; where on the car each sound is |
| `data.rs` | embedded driving sounds, rally school speech |
| `default_bank.rs` | engine selection for the viewer and offline renderer |
| `cabin/` | the rally cabin: our engine loops cleared of their noise, the idle, what the mixer synthesises |
| `loop_bank.rs` | a folder of engine loops as an FMOD bank |
| `mechanical.rs` | impact wrench |
| `grind.rs` | the H-shifter's missed shift |
| `car.rs` | whine, gear click, turbo, blow-off |
| `exhaust.rs` | pops, bangs, pop runs, engine fire |
| `effects.rs` | ignition, dog rings, cooler, wipers |
| `reflections.rs` | the engine off the roadside |
| `tyre.rs` | the ground under a wheel, squeal, wetness, gravel hits, off-road rattles |
| `flat.rs`, `verge.rs` | a flat tyre; bushes and trees against the body |
| `suspension.rs`, `driveshaft.rs` | squeaks, knocks, bottoming; driveshaft clunks |
| `impact.rs` | crashes: a hit, the body crumpling, pieces landing |
| `extras.rs`, `cues/` | the sounds 1.02 has no voice for, and when they play |
| `codriver.rs` | countdown, damage calls, speech queue |
| `custom_codriver.rs`, `preview.rs` | pace notes from a co-driver pack; a call to listen to |
| `world.rs` | wind, birds, siren, rain triggers, distance gain |
| `scripted.rs` | helicopter, bird hit, rally incident |
| `menu.rs` | service park ambience for the launcher |
| `fmod.rs` | community car FMOD banks, NGP daemon parameters |
| `mixer/` | renderer: voices, cabin, the car from outside, places, rain, FMOD tree, DSP effects, limiter, sound limit |
| `volumes.rs` | the player's volumes: a lever for each sound, and which voice is on which |
| `audition.rs` | the last seconds of the drive over again, for the pause menu's Sound page |
| `device.rs` | cpal output |
| `bin/rbr-sound.rs` | offline render of a recorded drive |

`data/fsb-vorbis/` holds the 7 Vorbis setup headers FMOD banks need (from `fsbex`, MIT).

## Tools

- `rbr-sound --recording X --out WAV [--stage NAME] [--seconds S] [--from S] [--camera inside|chase|trackside]
  [--no-codriver] [--volumes O,C,E,G,R,K,S] [--log CSV] [--events CSV] [--solo LAYER] [--car N]
  [--ngp-physics FILE [--rsf-car PACK|ID] [--default-bank]]`: renders a drive through `rbr-standalone --live --boot --frames -`
  to a stereo WAV and prints each one-shot's made and refused counts. Options are in the binary's doc comment.
- `cargo run --release -p rbr-sound --example menu -- OUT [SECONDS] [VOLUME]`: service park ambience to a WAV.
- `cargo run --release -p rbr-sound --example sweep [SECONDS]`: an rpm sweep on the audio device.

The menu and sweep examples need no game data. Drive renders still need their stage and car data.
Direct RSF car selection uses `RBR_RSF`.
