# Engine loops per car (trial)

Offline loops for the Golf and the A110, to hear whether a tuned render beats the shared `i4` bank. Nothing here is in the game.

- `engines.py`: each car's engine as an engine-sim script, from its homologation form (F) or guessed (G).
- `build.py CAR OUT ESIM_REPO`: the in-pipe pressure per rpm, on and off load, from `engine-sim-export`
  (github.com/kadaxo/engine-sim-community-ultimate @ `86d84c3`, MIT; its impulse responses are not used), then our wave steepening,
  jet noise and pipes (`pipes.py`), induction (`intake.py`), valve gear and cabin. `--mix-only` keeps the renders in `OUT/raw`.
- `trace.py CAR.json OUT.csv`: a drive over the car's gears. `cargo run --release -p rbr-sound --example engine_trial` plays a loop
  folder, an FMOD bank or the default bank over it through the game's mixer.
- `measure.py WAV OUT.json [--trace CSV]`: third octaves and order levels per rpm, for a render or a real recording.
