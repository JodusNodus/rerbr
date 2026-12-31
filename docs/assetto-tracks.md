# Assetto Corsa tracks

ReRBR turns an Assetto Corsa track into a stage. This is experimental, so a stage can have faults. Converted stages are for
your own use: do not pass on a track or a stage made from it without its author's permission.

## In the launcher

1. Get a track. **Get more stages…** on Library > Stages links AC Rally Central and Assetto Corsa Club, whose tracks come as
   archives. A track you have in Assetto Corsa is a folder in `content/tracks`.
2. Drop the `.zip`, `.7z`, `.rar` or folder on the launcher, or choose it on **Import**. A folder with several tracks works
   too. Your file is only read.
3. Each layout becomes a stage on Library > Stages, with "Assetto Corsa import" as its source. A layout whose AI line is a
   closed loop without start and finish markers becomes a circuit.

A large track takes much longer than a small one. Cancel leaves nothing behind. When a layout cannot be converted, Import
says why.

## What a track needs

- An AI line, `ai/fast_lane.ai`: the stage follows it.
- `data/surfaces.ini`, with the grip of its surfaces.
- Start and finish markers (`AC_AB_START` and `AC_AB_FINISH`), unless it is a circuit.
- Models that are not protected.

## What carries over

- **Looks.** Colour textures, normal maps and highlights are drawn in ReRBR's own light. Reflections are not.
- **Custom Shaders Patch.** Its trees and its grass are drawn. A tree is its model near you and flat cards further off. Its
  other effects are left out.
- **Left out.** Scripts, animated scenery and animated people.
- **Grip.** Each surface becomes the nearest of Richard Burns Rally's, so grip and bumps come close to Assetto Corsa's.
- **Tyres.** One kind of tyre serves the whole stage: the gravel one when more than half of the route is gravel or dirt.
- **Pace notes.** ReRBR makes them from the route. Drive the stage once to check them.

## On the command line

`rbr-ac-tracks` does the same from the source code, with more options (`rbr-ac-tracks ac --help`):

```sh
cargo build --release -p rbr-ac-tracks
# List every layout in Assetto Corsa's track folder and whether it can be converted
target/release/rbr-ac-tracks import /path/to/assettocorsa/content/tracks
# Convert one
target/release/rbr-ac-tracks import /path/to/assettocorsa/content/tracks --track thizy
```
