# Our engine loops

Renders an engine's loops (`docs/cars.md` "The folder") from its data and fits them to recordings of real cars. The engines of the default banks
(`notes/sound.md` "Default engine banks") are here, `banks/<kind>/`, their loops in `crates/rbr-sound/sounds/engines/<kind>/`; each of our own
cars has its engine and its loops in rerbr-cars, `cars/<id>/sound/` and `Engine/`, where `./car sound <id>` runs this. Development tools: the
game plays the loops, it runs none of this, and no recording is in the loops or in a repository.

An engine is a folder with

- `engine.toml`: the engine and its pipes, from its homologation form (F) or guessed (G), and the loops' length and rpm. `engines.py` says
  what each key is.
- `voice.json`: how it is heard outside and in the car, on and off load (`voice.py` says what each value is). `fit.py` writes it.

The steps:

- `build.py FOLDER OUT ESIM_REPO --ship DIR`: the in-pipe pressure per rpm, on and off load, from `engine-sim-export`
  (github.com/kadaxo/engine-sim-community-ultimate @ `86d84c3`, MIT, in ESIM_REPO; its impulse responses are not used), then our wave
  steepening, jet noise and pipes (`pipes.py`), induction (`intake.py`), valve gear, Roots blower and what the air and the body do (`voice.py`),
  each loop turned to its neighbour's crank angle, encoded into DIR with ffmpeg. The same folder gives the same files, byte for byte. The
  renders stay in `OUT/raw`: `--raw-only` stops there (for `fit.py`), `--mix-only` mixes them again.
- `measure.py WAV OUT.json [--fires N] [--part FROM TO]... [--blower R]`: a recording by its engine's orders, per 1000 rpm on and off load:
  each half order's line, the noise between the lines per octave, and the low, middle and high zone, against the whole.
- `fit.py FOLDER RAW --inside CLIP.json... --outside CLIP.json...`: the voice that brings the loops nearest to all the clips at once.
- `trace.py CAR.json OUT.csv [--sweep]`: a drive over the car's gears, or a slow sweep. `cargo run --release -p rbr-sound --example
  engine_loops -- OUT_DIR TRACE.csv NAME=SOURCE...` plays an `Engine/` folder, an FMOD bank or a default bank (`I4Turbo`) over it through the
  game's mixer, and `measure.py WAV OUT.json --trace TRACE.csv` reads the sweep as it reads a recording: that is what to compare.

Choosing recordings: the engine in the car's own state of tune, revs that rise and fall, seconds without speech or music (`--part`). In the car a
camera without bass (the low zone 10 dB or more under the whole at most speeds) tells nothing of the engine.

Needs python with numpy and scipy, ffmpeg with libvorbis, and the exporter built from its repository.
