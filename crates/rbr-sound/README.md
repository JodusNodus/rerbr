# rbr-sound

ReRBR includes driving effects, a co-driver, default engines and service park sounds. Cars can supply their own
engine loops or a community FMOD bank. Only rally school speech uses the player's `audio.dat` in the game.
See [Gameplay sound](../../notes/sound.md) for the sources and mix.

## Modules (`src/`)

| Module | Contents |
| --- | --- |
| `lib.rs` | `Models` (one step's `Inputs` and `Scene` to commands), `Player` (live drive) |
| `voice.rs` | voice commands |
| `data.rs` | embedded driving sounds, rally school speech, optional 1.02 comparison bank |
| `default_bank.rs` | engine selection for the viewer and offline renderer |
| `mechanical.rs` | gear grind and impact wrench |
| `engine.rs` | granular `CEngine`, `mix_scale`, `Rng` |
| `car.rs` | whine, gear click, turbo, blow-off |
| `exhaust.rs` | pops, bangs, pop runs, engine fire |
| `effects.rs` | ignition, dog rings, cooler, wipers |
| `reflections.rs` | the engine's two reflections |
| `tyre.rs` | surface loops, rumble, wetness, gravel hits, off-road rattles |
| `suspension.rs`, `driveshaft.rs` | squeaks, knocks, bottoming; driveshaft clunks |
| `impact.rs` | crashes: a hit, the body crumpling, pieces landing |
| `codriver.rs` | pace-note phrases, countdown, damage calls, speech queue |
| `world.rs` | wind, birds, siren, rain triggers, distance gain |
| `scripted.rs` | helicopter, bird hit, rally incident |
| `menu.rs` | service park ambience for the launcher |
| `fmod.rs` | community car FMOD banks, NGP daemon parameters |
| `mixer/` | renderer: voices, rain, FMOD tree, DSP effects, sound limit |
| `volumes.rs` | the player's volumes: a lever for each sound, and which voice is on which |
| `audition.rs` | the last seconds of the drive over again, for the pause menu's Sound page |
| `device.rs` | cpal output |
| `bin/rbr-sound.rs` | offline render of a recorded drive |

`data/fsb-vorbis/` holds the 7 Vorbis setup headers FMOD banks need (from `fsbex`, MIT).

## Tools

- `rbr-sound --recording X --out WAV [--stage NAME] [--seconds S] [--from S] [--camera inside|chase|trackside]
  [--no-codriver] [--retail] [--volumes O,C,E,G,R,K,S] [--log CSV] [--events CSV] [--solo LAYER] [--car N]
  [--ngp-physics FILE [--rsf-car PACK|ID [--no-fmod]] [--default-bank]]`: renders a drive through `rbr-standalone --live --boot --frames -`
  to a stereo WAV and prints each one-shot's made and refused counts. Options are in the binary's doc comment.
- `cargo run --release -p rbr-sound --example menu -- OUT [SECONDS] [VOLUME]`: service park ambience to a WAV.
- `cargo run --release -p rbr-sound --example sweep [SECONDS]`: an rpm sweep on the audio device.
- `cargo run --release -p rbr-sound --example listen -- DIR`: 1.02's sounds and ours as WAVs, for `scripts/sound-listen.sh` (the listening page).

The menu and sweep examples need no game data. Drive renders still need their stage and car data.
Only the listening page and the explicit `--retail` or `--no-fmod` comparisons read the original sound bank
from `RBR_DATA` and mix settings from `RBR_PATCH`. Direct RSF car selection uses `RBR_RSF`.
