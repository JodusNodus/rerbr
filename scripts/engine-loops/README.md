# The built-in cars' engine loops

Renders each built-in car's `data/cars/<id>/Engine/` (`docs/cars.md` "Sound", `notes/sound.md` "The built-in cars' engine
loops"). Development tools: the game plays the loops, it runs none of this.

- `build.py CAR OUT ESIM_REPO --ship data/cars/<id>/Engine` (CAR `golf` or `a110`): the in-pipe pressure per rpm, on and off
  load, from `engine-sim-export` (github.com/kadaxo/engine-sim-community-ultimate @ `86d84c3`, MIT; its impulse responses are
  not used), then our wave steepening, jet noise and pipes (`pipes.py`), induction (`intake.py`), valve gear and cabin
  (`voice.py`), encoded with ffmpeg. The renders stay in `OUT/raw`; `--mix-only` mixes them again.
- `engines.py`: each car's engine as an engine-sim script, from its homologation form (F) or guessed (G).
- `voices.json`: what `voice.py` takes per car, written by `fit.py CAR RAW_DIR CLIP.json...`: the values that bring the sound in
  the car closest to real onboards. The clips are measured only, by `measure.py WAV OUT.json`; no recording is in the loops
  or in the repository.
- `trace.py CAR.json OUT.csv`: a drive over the car's gears. `cargo run --release -p rbr-sound --example engine_loops -- OUT_DIR
  TRACE.csv NAME=SOURCE...` plays an `Engine/` folder, an FMOD bank or the default bank over it through the game's mixer;
  `measure.py WAV OUT.json --trace CSV` measures the result.

Needs python with numpy and scipy, ffmpeg with libvorbis, and the exporter built from its repository.
