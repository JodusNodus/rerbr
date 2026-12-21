# Ardennes roadside props

The original ReRBR models and procedural textures use the program's GPL-3.0-or-later licence.
The downloadable zip includes the scripts and licence. No game files or downloaded models are inputs.

From the repository root, use Python 3 with NumPy, Pillow and the DejaVu Sans Bold font.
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

## Grasses and wild plants

The twelve original plant models use two slightly tilted planes with four triangles in total.
Each GLB embeds one 512 × 256 PNG containing two different silhouettes. Keep the masked,
double-sided material, turn collision off and sink the roots slightly into the verge.
Vary heading and size within a patch. In a dense stand, batch the plants by cell and texture.
Overlapping transparent areas still cost fill rate.

Open `vegetation.jpg` for the plant sheet or `index.html?category=vegetation` for the
individual GLBs. The generator in `scripts/stage-props/plants.py` draws stems, tapered
leaves and seed heads from the plant ID and view number. The same inputs reproduce both views.
