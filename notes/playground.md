# Playground: rerbr's test courses

The Playground is our mixed-surface practice stage (667 × 433 m, gravel and tarmac). Its generator, plan, look and
history live in rerbr-tracks (`crates/rerbr-playground`, `notes/playground.md`), like the Spa stages'. Players add the
built stage to their library. This repository holds the four prepared courses its driving checks use.

`data/playground-stages.tar.xz` (5.4 MB) holds `track-1999999_M.{col,trk,dls,lbs,mat,fnc,ini}` of each course. The
collision and materials are shared as hard links. `scripts/playground-stage.sh [COURSE]` unpacks them all once into
`target/playground-tests/` and prints the course's stage stem.

| Course | Route |
| --- | --- |
| `verification` (default) | The free-roam lap over tarmac, gravel, both pads and the jumps, 3.5 km, timed, finishing 55 m before the spawn |
| `smooth` | The level gravel lane at y=559 of the plan |
| `washboard` | The gravel lane with 107 m of 25 mm ribs, 2 m apart |
| `jumps` | The gravel lane with crests of 0.6, 1.5 and 3 m |

- **Without the drawn stage:** there is no `btb.ini` and no BTB folder. The physics program reads them only for free
  roam and a stage's own weathers, which these courses do not set. The viewer needs a stage built in rerbr-tracks.
- **Refreshing the archive:** needed when the Playground's collision, driveline or lanes change, or when `rbr-btb`
  prepares stages differently (`BUILD` in its `stage.rs`). The gates no longer prepare the courses, so they do not
  notice such an `rbr-btb` change themselves. In rerbr-tracks, with its `rerbr` link at the checkout to build
  against, run `scripts/playground-stages.sh OUT.tar.xz`. It says whether the result differs from the archive here.
  Copy a changed one in with new baselines (`scripts/gate.sh --rebaseline`, `scripts/ngp-playground-check.sh --record`).

`scripts/gate.sh` and `./dev ngp-gate` drive all four ([verification.md](verification.md#driving-gates)).
`scripts/playground-check.sh` alone drives the Golf over `verification` and needs a finish and a trace.

For the paired comparison, run `scripts/playground-stage.sh` first, then use
`rbr-standalone --boot --car-tests --ct-tests stage --top-speed 20 --car-pack DIR --car-model FILE.sgc --ngp-physics FILE --data DIR`.
With the VW Golf II GTI 16V GrpA pack both drivers reached 3,531.06 m at the 20 m/s cap. Physical took 238.79 s and
NGP 239.52 s, with 0.58 km/h RMS speed difference and all seven metrics within tolerance.
