# Playground's prepared courses

The Playground is our mixed-surface practice stage, gravel and tarmac. It is made in rerbr-tracks (`crates/rerbr-playground`,
`rerbr-tracks/notes/playground.md`), and players add the built stage to their library. This repository holds four prepared courses
of it, which the driving checks use: `data/playground-stages.tar.xz`, unpacked by `scripts/playground-stage.sh [COURSE]` into
`target/playground-tests/`. The script prints the course's stage stem.

| Course | Route |
| --- | --- |
| `verification` (default) | The free-roam lap over tarmac, gravel, both pads and the jumps: 3.5 km, timed, finishing 55 m before the spawn |
| `smooth` | The level gravel lane |
| `washboard` | The gravel lane with 107 m of ribs 25 mm high, 2 m apart |
| `jumps` | The gravel lane with crests of 0.6, 1.5 and 3 m |

- **Who drives them:** `scripts/gate.sh` and `./dev ngp-gate` all four ([verification.md](verification.md#driving-gates)),
  `scripts/playground-check.sh` alone `verification`, for a finish and a trace. `--car-tests --ct-tests stage` drives Physical and NGP
  over it side by side (`rbr-standalone --help`).
- **No drawn stage:** a course has no `btb.ini` and no BTB folder. The physics program reads those only for free roam and a stage's
  own weathers. The viewer needs a stage built in rerbr-tracks.
- **Making them again** is due when the Playground's collision, drive line or lanes change, or when `rbr-btb` prepares stages
  differently (`BUILD` in its `stage.rs`). No check here notices the second. In rerbr-tracks, with its `rerbr` link at the checkout to
  build against, run `scripts/playground-stages.sh OUT.tar.xz`. It says whether the result differs from the archive here. A changed one
  goes in with new baselines: `scripts/gate.sh --rebaseline` and `./dev ngp-gate --record NEW.json`.
