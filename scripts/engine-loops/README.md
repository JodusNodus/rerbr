# Our engine loops

Renders each built-in car's `data/cars/<id>/Engine/` (`docs/cars.md` "Sound") and the default banks'
`crates/rbr-sound/sounds/engines/<kind>/` (`notes/sound.md` "Default engine banks", "The built-in cars' engine loops").
Development tools: the game plays the loops, it runs none of this.

- `build.py CAR OUT ESIM_REPO --ship DIR` (CAR `golf`, `a110`, `sierra`, or a default bank's `i3t`, `i4`, `i4t`, `boxer4t`, `i5t`, `i6`,
  `v8`; ESIM_REPO a checkout of the repository named next; DIR the folder above): the in-pipe pressure per rpm, on and off
  load, from `engine-sim-export` (github.com/kadaxo/engine-sim-community-ultimate @ `86d84c3`, MIT; its impulse responses are
  not used), then our wave steepening, jet noise and pipes (`pipes.py`), induction (`intake.py`), valve gear and cabin
  (`voice.py`), each loop turned to its neighbour's crank angle, encoded with ffmpeg. The renders stay in `OUT/raw`:
  `--raw-only` stops there (for `fit.py`), `--mix-only` mixes them again.
- `engines.py`: each engine as an engine-sim script, from its homologation form (F) or guessed (G), and its loops' length and rpm.
- `voices.json`: what `voice.py` takes per car, written by `fit.py CAR RAW_DIR CLIP.json...`: the values that bring the sound in
  the car closest to real onboards. The clips are measured only, by `measure.py WAV OUT.json
  [--fires N]` (N the cylinders); no recording is in the loops
  or in the repository.
- `trace.py CAR.json OUT.csv`: a drive over the car's gears. `cargo run --release -p rbr-sound --example engine_loops -- OUT_DIR
  TRACE.csv NAME=SOURCE...` plays an `Engine/` folder, an FMOD bank or a default bank (`I4Turbo`) over it through the game's mixer;
  `measure.py WAV OUT.json --trace CSV` measures the result.

Needs python with numpy and scipy, ffmpeg with libvorbis, and the exporter built from its repository.
