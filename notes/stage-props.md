# Ardennes roadside props

The original ReRBR props and procedural textures use the program's GPL-3.0-or-later licence.
The four people use the MIT-licensed Microsoft Rocketbox assets described below.
The downloadable zip includes the scripts and licence. The optional woodland and verge strips use CC0 bakes.

From the repository root, use Python 3 with NumPy, Pillow, the DejaVu Sans Bold font and `rsvg-convert` from librsvg.
The optional thumbnails use Blender 5 with Cycles. Use a fresh output directory.

```sh
out=target/stage-props
python3 -B scripts/stage-props/build.py "$out"
blender -b --factory-startup --python-exit-code 1 --python scripts/stage-props/render.py -- "$out"
python3 scripts/stage-props/catalogue.py "$out"
```

Open `index.html` for the catalogue or `sheet.jpg` for the overview. Adding a local
`example.jpg` before the catalogue step includes that preview in the gallery and zip.
The model folders and `props-index.json` suffice for placement. Pass the index with
`--props-index` to the track maker or editor. To append to an existing library, run
`python3 scripts/stage-props/install.py "$out" ~/rerbr-tracks/assets`.
Matching entries are reused and conflicts stop the install. Restart an open editor to reload the index.
A source-library rescan can drop custom entries. Run the installer again if needed.

Use the copied ID in a version 2 edits file's `props` array. Coordinates are map east and north
in metres, yaw is clockwise from north. An example facing south follows.

```json
{"kind":"model","id":"rerbr/village_stop","e":480,"n":-394,"yaw":180,"scale":1}
```

Each GLB has one material and an embedded PNG, with +Y up, +Z front and a centred foot.
The catalogue lists width, depth and height. The collider is the builder's bounding box.
Keep the shelter, closed gate and table outside driveable space. The spectator rail, reflector post
and temporary barricade are decorative. A power pole's box includes its crossarm.
The editor preview in the local track-maker build showed a rotated shelter. Its preview applies
the glTF frame conversion both on vertex upload and in the model matrix. Check placement in a bake.

## Spruce and field boundaries

See `stands.jpg` for the eight original models in `stands.py`. Use `spruce_young`,
`spruce_edge`, `spruce_stand` and `spruce_old` with the `rerbr/` prefix. Four crossed
views share one 1024 × 704 texture and eight triangles. Turn neighbours independently.
Group young trees on the same plot and leave room for the low branches of open-grown spruce.

`rerbr/hedge_hawthorn`, `rerbr/hedge_hazel`, `rerbr/hedge_beech` and
`rerbr/hedge_blackthorn` each have two bowed faces with four panels per face, 16 triangles
and one 1024 × 256 cutout. Align the local X axis along the boundary. Overlap the ends
slightly, alternate direction and leave breaks for gates. These are visual props.

## Ardennes trees

`woodland.py` builds three summer variants each of oak, beech, birch, alder and hornbeam
and three broken trunks from deterministic branch and leaf geometry. See `trees.jpg`.
Place them by ID, for example `rerbr/tree_oak_2`, `rerbr/tree_alder_3` or `rerbr/tree_snag_1`.
Scale and turn neighbours independently. Leave room around the wider oaks and sink the base
of a tree on a bank. All eighteen are visual props in the Forest selection.

A living GLB contains 132 triangles in one masked material. The first four are crossed
silhouettes projected from the same branch structure as the solid wood. The remaining
128 form the trunk and five forks. Each 1280 × 800 texture holds two 640 × 736 views over
a 64-pixel bark strip. Broken trunks are 130 triangles and use only a 1280 × 64 bark map.
The track maker loads these at 640 × 400 and 640 × 32 respectively through its texture cap.
Playground packs the originals and handles the timber distance cut separately. Keep the
quad order and triangle counts in sync with `rerbr-playground/src/woodland.rs` and `scenery.rs`.

## Verge and woodland strips

For the twelve extra strips, copy the archive's `strips/` directory into `$out/` before
running `build.py`. To regenerate the PNGs locally, run
`python3 -B scripts/stage-props/strips.py "$out"` first. It combines our procedural plants
with the local grass and nettle cards in `~/rerbr-tracks/assets/catalogue/tufts/cards-v1`
and tree and bush bakes in `~/rerbr-tracks/spa-chevron/cache/trees`.
A build without the directory omits these models.

Each GLB uses eight triangles and one masked texture. Align local X with the bank, with
the front facing local +Z, then stagger and turn adjacent strips to break up the outline.
Use `rerbr/sward_bloom` on a shoulder, `rerbr/scrub_fern` below trees and
`rerbr/stand_mixed` behind individual trees on distant slopes. See `strips.jpg` for all twelve.

## Grasses and wild plants

The twelve original plant models use two slightly tilted planes with four triangles in total.
Each GLB embeds one 512 × 256 PNG containing two different silhouettes. Keep the masked,
double-sided material, turn collision off and sink the roots slightly into the verge.
Vary heading and size within a patch. In a dense stand, batch the plants by cell and texture.
Overlapping transparent areas still cost fill rate.

Open `vegetation.jpg` for the plant sheet or `index.html?category=vegetation` for the
individual GLBs. The generator in `scripts/stage-props/plants.py` draws stems, tapered
leaves and seed heads from the plant ID and view number. The same inputs reproduce both views.

## Belgian Ardennes selection

The catalogue writes `props-belgium.json` beside the complete index. After installing, run
`python3 scripts/stage-props/curate.py ~/rerbr-tracks/assets` to include suitable local third-party
props with their existing credits. Pass the resulting path to `--props-index` for new stages.
Keep the full index for existing edits that use other IDs. The regional list describes the
setting, not the country of manufacture. The gallery filters on region, setting and category.

The twelve `rerbr/be_*` models in `belgium.jpg` use one material each and 48–624 triangles
(track-maker model loader). The red chevrons, blue distance plate, pole mount and alternating
blocks follow [Wallonia's bend photographs](https://securotheque.wallonie.be/b-dimensionnement-horizontal/b-largeur-de-voiries-profil-en-travers/b-virages/signalisation-des-virages).
The pedestrian board and side-road closure use the C19 and C3 motifs from the
[Belgian rally guide](https://centredecrise.be/fr/file/521/download?token=_-Odwvxj#page=37).
All artwork is procedural. These are scenery approximations.

Space rail and concrete spans at 4 m. The concrete pole is a standalone sign support with
no wires. The rail, blocks, pole and timber piles have box collision. Tape, temporary
closures, free-standing signs, pasture wire and stiles are decorative. Keep their footprints
outside the driving line. Alternate the loose piles with the strapped stack along logging tracks.

## Local mesh reductions

The separate Blender tool uses locally installed third-party models, including full Poly Haven
scans alongside the indexed `lo` files. Keep the output outside the original ReRBR pack.
The ten replacements total 6,436 triangles against 52,760 in the old index. The track-maker
loader measured matching material part counts and bounds within 0.1 mm on each axis.
The boulder uses the intact scan because the indexed proxy has holes.

Generate in a fresh directory, inspect the previews and copy its `simplified` directory into
the library once. Run the last two commands again after a rescan. Add `--original` to
`select_meshes.py` to restore the previous entries, then regenerate the regional selection.

```sh
library=~/rerbr-tracks/assets
out=target/local-reductions
blender -b --factory-startup --python-exit-code 1 -P scripts/stage-props/simplify.py -- "$library" "$out"
blender -b --factory-startup --python-exit-code 1 -P scripts/stage-props/render.py -- "$out"
test ! -e "$library/simplified" && cp -R "$out/simplified" "$library/"
python3 -B scripts/stage-props/select_meshes.py "$library"
python3 -B scripts/stage-props/curate.py "$library"
```

The stable model IDs resolve to the selected geometry on the next bake. Existing baked stages
keep their geometry. Each replacement retains source attribution and licence in `SOURCE.json`
and a copy of the old entry in `original.json`.

## Farmyards and people

The twelve models in `farm.jpg` include a parked tractor, tipper, water bowser and ring feeder.
Each uses one material and box collision. Leave space around the trailer drawbars. The cattle
and people are static scenery without collision. Place them behind the fence. The adult
grazers use 1,284 triangles each and face local +X. The tractor faces +Z.

`people.py` poses the far meshes of four [crowd figures](../crates/rbr-render/assets/crowd/CREDITS.md)
using the shipped clips and inverse bind matrices. The resulting GLBs have no rig or crowd logic.
Each contains the Microsoft Rocketbox MIT notice. The source zip includes the contributing
avatars, clips, licence and crowd packer. Use the existing crowd system for animated spectators.

Each cow has an individual coat, continuous neck profile and smoothed normals across the
texture seams. The calf uses 1,224 triangles. All four use one material each. Run
`blender -b --factory-startup --python-exit-code 1 -P scripts/stage-props/pasture.py -- "$out"`
between rendering and catalogue generation to include the pasture scale preview.

## Weathering and facility boards

The builder bakes wear into colour textures by material and model ID. Paint fades and chips,
tyres collect clay, and timber and masonry stain. People, plants and livestock keep their own textures.
The sixteen non-colliding facility models share six 512 px textures. The entrance map uses
`notes/playground.svg`. The arrow and warning boards can also be placed individually.

For the local editor library, run `python3 scripts/stage-props/weather_library.py ~/rerbr-tracks/assets`
after choosing mesh reductions. It writes imported prop and wrapped bale variants under
`weathered/` and keeps the originals and attribution. Use `--restore` before changing the mesh
selection. Run `curate.py` again after either change. These variants stay outside the portable pack.
