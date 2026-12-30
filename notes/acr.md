# Assetto Corsa Rally conversion

Assetto Corsa Rally (ACR, Unreal Engine 5.6) stages and stage mods read from the player's own install and written as BTB
stages, in `crates/rerbr-acr-stages` on the BTB writer the converters share (`crates/rbr-btb-writer`). The mods come first
(user decision 2026-12-30); the game's own stages go through the same code. A mod brings its ground, road and course, and
names the game's trees, houses and props, so the game must be installed. Evidence below is from build 26756580 (UE 5.6.1)
and four mods: Goesselsberg, Rallye du Touquet v0.5.2, Tossa - Sant Feliu v0.9.8 and Lousã v0.3 (a kit, [Kits](#kits)).

Commands: `rerbr-acr-stages list`, `import VARIANT`, each with `--install` and `--mods FOLDER`; for a look into the files
`ls PREFIX`, `dump PACKAGE [CLASS]` and `material PACKAGE`.

An import writes the same files every time, so two builds can be compared file by file: what is read on several cores is put
back in the order of the files, and nothing takes its number from a hash map. Tossa's 20 km (22 million drawn and 15 million
collision triangles) peak at 10.2 GB of memory, a 9 to 13 km stage at about 4. That stage takes 6.4 GB of video memory.
Loading times are below under [Loading](#loading).

## Install and mods

- The game keeps everything in IoStore containers in `acr/Content/Paks/` (`.utoc` and `.ucas`, not encrypted). Mods are
  containers too, in `Paks/~mods/` or in any folder given with `--mods` (`content.rs`). A file of a mod goes before the game's.
- The stage list is the data tables in `/Game/Data/Database/Main/TrackSelection` (`DT_Levels`, `DT_DataLayers`, `DT_TracksLocations`, `DT_Tracks`,
  `DT_TracksVariants`; `listing.rs`). Every mod carries a copy with its own rows added, so all versions of a table are read and the first
  container to bring a row names it.
- A variant names a level, the data layers it switches on, its sectors' lengths and the start's coordinates. The game's own
  names are translation keys, so their titles are made from the ids. Mods write theirs out.
- The stage card's picture is the one the game's menu shows of the variant (`VariantImage`, a row of `DT_TracksTextures`), a kit's
  the `.tpk` its spec names under `Menu.Art` (64 bytes of header, then BC1). Tossa and Lousã have photos, the Touquet stages drawings of
  their height profile. Goesselsberg shows the game's Welsh stages, so a mod's stage with one of the game's own pictures has none, and the
  viewer renders it as for the other games.
- Goesselsberg's ids are crossed by its author: the variant whose id ends in `_reverse` drives forward. `import::is_reverse` goes by
  the id and only picks the picture's bend, so nothing but the picture is affected.

## Containers

`container.rs`; the layout was checked against CUE4Parse (`notes/references/README.md`).

- `.utoc` version 8: magic `-==--==--==--==-`, header size at byte 20, then the counts of entries, blocks, methods and partitions.
  Chunk ids of 12 bytes follow, the last byte the type: 1 a package, 2 its bulk data, 5 the script objects' names. Offsets and lengths are
  5 + 5 bytes, big-endian. Blocks are 12 bytes: offset 5, packed size 3, size 3, method 1.
- Blocks are Oodle packed. The `oozextract` crate (MIT) unpacks them; no Oodle library is needed.
- `global.utoc` holds the names of the engine's and the game's classes, which packages refer to by hash.

## Packages

`package.rs`.

- A package lists its names, the packages it imports (names with a separate array of numbers), its exports and their
  classes. After the names come a pad (size as u64), the bulk map (32 bytes an entry) and the exports.
- Bulk data with flag 0x40 lies in the export, with 0x800 in an optional file the game does not ship, and otherwise in the
  `.ubulk` at the entry's offset.
- A level draws only the actors it lists: after the `Level` object's properties come a count and export numbers + 1. Lebiez leaves
  out 1,455 components this way and Goesselsberg 864. Drawing them put old versions of the stage over the new one.
- `level.rs` loads the level, what it streams (`LevelStreaming*`, world partition cells) and the data layers the variant asks
  for. An actor or component marked hidden is left out.

## Properties

`props.rs`, `schema.rs`, `schema.txt`.

- Cooked packages store properties by slot number, without names. `schema.txt` has the names and types of the classes the
  import reads, 164 lines, written by `scripts/gen-acr-schema.py` from a type map (`.usmap`) of the build. Another build of the
  game can move slots; a new table is then needed, and the reader fails with an error instead of reading wrong values where
  a type does not fit.
- A soft reference is a package name, an asset name and a string; an optional is a u32 and the value; sets and maps start with the
  list of removed entries; colours lie as B, G, R, A.
- Instanced components end in their matrices: a count of properties changed by the construction script (28 bytes each), the
  cached bounds, four u32, then element size, count and the matrices.

## Frame

- Unreal is left handed, z up, in centimetres: a point goes to `(x, -y, z) / 100`. The baked collision is in metres with height second:
  `(x, h, y)` goes to `(x, -y, h)` (`frame.rs`). Mirrored placements turn their triangles round.

## Static meshes

`mesh.rs`.

- Levels of detail hold positions, normals, several UV sets, vertex colours and indices. A mesh without colours counts as
  painted white, one without a second UV set has the first twice.
- A mesh's last bytes give each level's screen size and the bounds. A level takes over where radius / (distance × tan(half view))
  falls under its size; the view is taken as 54 degrees. A level of size 0 never shows.
- Trees end in an impostor (`M_Impostor`, a card whose shader picks a view) and a billboard. The impostor is not drawn: the mesh
  before it is kept to twice its distance (a guess), then the billboard comes.
- A component with a virtual texture and `VirtualTextureRenderPassType` 0 is only painted into that texture (4,192 on Tossa). Drawing
  them doubled the ground.

## Textures

`texture.rs`.

- Plain textures (BC1, BC3, BC5, BC7, BGRA8, grey) and virtual ones: tiles of 128 texels with a border of 4, addressed by the
  interleaved bits of x and y.
- `SRGB` false on a colour texture means raw values, already linear.

## Materials

`material.rs` follows a material instance to its master and collects what each sets. `look.rs`, `layer.rs`, `ground.rs` and
`mixture.rs` turn that into a texture, a tone and layers. The formulas come from the game's compiled shaders (DXIL, output 3 of the
base pass), taken apart to learn how the parameters combine. As with DiRT Rally's road blend, the note and the code hold the
formula and no shader code. `lum` is `dot(c, [0.2126, 0.7152, 0.0722])`, all in linear light.

- Where faces are seen from one side only (the material is not `TwoSided`), the import writes `ReRbrOneSided=1`. Tossa's walls
  hold each triangle twice, and the wrong one turned them black.
- A `Masked` material is cut where its alpha passes `OpacityMaskClipValue`. The importer writes a steep edge there
  (`look::cut`, steepness 8 is ours) and mips that keep the share of drawn texels (`rbr_image::encode_cut`). With the soft alpha the
  renderer took leaves for glass and drew the haze behind them over them.
- Every material carries `ReRbrMeasured=1` (`notes/btb.md`): the colours are real reflectances, and the easing for RBR's painted
  textures is off.
- Water is Unreal's water shading model or the game's `M_Water`. It is written as `ReRbrWater`, still, and always drawn where it
  stands.

### Colours

`out = (lerp(c, lum, 1 - saturation) × brightness × tint) ^ contrast × intensity`

- Ground and roads: the controls' x, y, z are brightness, saturation, contrast; intensity `BaseColorIntensity`.
- Props (`M_Simple`, `M_MasterMaskedSurfaces`, `M_MasterBuildings`, `M_MasterDecals`): saturation, brightness, contrast; intensity
  `Global_ColorIntensity`, default 1.5. Decals have none.
- Trees (`M_SpeedTree`): `BaseColorIntensity`, 2 on 601 materials and 1 on 102.
- Grass (`M_GrassNew`): the mean of `ColorVariation` × `(1 + (r - 0.5) × Color Details Intensity)`, or its own texture where
  `Use Color Variation` is off (unset counts as on, a guess); then `GrassLighting_DesaturationDry` 0.2 and `GrassLighting_ColorDarkening` 0.8.
  Terrain layers marked `Material<N>IsGrass` get the same two. Nothing else does.
- Asphalt (`M_AsphaltMaster_Adv`): `saturate(v × (1 + 2C) - C) × Base_Tint × BaseColorIntensity`, C `BaseContrast`.

### Terrain

`M_TerrainMaster_light`: nine tiled materials, the first the base, the others laid over each other in order by the masks `MasksA` (2 to 5)
and `MasksB` (6 to 9), raw values. `Material<N>Size` is a repeat in metres. A mask is read at minus the world position over
`TileSize(meters)`, wrapped.

- The renderer sums four layers by one mask. A tile keeps the four that cover most of it and folds the rest into the nearest in
  colour.
- `Material<N>SimplifiedLayer` takes texture and size from the nearest full layer before it, with its own tint and controls.

### Mixtures

Four masters lay layers over each other by one rule. The renderer has it as a layer mode (`ReRbrLayerRise`).

`w = sat(lerp(-C, C + 1, sat(2a - 1 + h)))`: a layer lies where its height `h` rises over its paint `a`; `C` is the contrast.

| Master | Layers | `a` | `h` |
| --- | --- | --- | --- |
| `M_ServiceParkTerrain` | materials 1 to 4 on the plan | `sat(2 × paint - 1 + noise)`, paint the vertex's g, b, a | blue of `Material<N>Packed` |
| `M_TwoTileableMaterialsBlend2` (Tossa's rocks) | Mat1, Mat2, the terrain under it | vertex red; the terrain by vertex green × `TerrainBlendVCMultiply` ^ `TerrainBlendVCPower` | z of `Mat1_Packed`, `1 - z` unless `BlendInvert` |
| `M_AsphaltMaster_Adv` with `IsTrim` (road edges) | Trim, the asphalt over it; an outer edge has the terrain over it | the `Mask` texture's red × `TrimTransitionMultiply` ^ `TrimTransitionPower` | the Trim's own height |
| `M_RoadSurface_Layered` (gravel) | packed, loose, stones | the distance to the road's middle, from the second UV set | blue of `Layer<N>_Packed` |

Guesses: the paint noise at its mean, 0.25; a gravel road's bumps at their mean height; under a rock or an outer edge the one terrain
layer that shows most there; `InvertTrimHeigth` read as the height the other way up.

Left out: the darkening of ground seen flat (it comes in at 400 to 500 m), macro contrast and noise at road edges, base
variation, grime, oil and tyre marks, ruts and grooves, grass taking the colour of the ground under it, paint overrides on single
components.

Tossa's verges have a pale line beside the asphalt (`Ground062L`, 0.58, 0.42, 0.24, times 2). That is what the mod's values give. The
mod's own menu pictures do not show it, and why is not found.

## Collision

`collision.rs`, `solid.rs`, `surface.rs`.

- The game bakes a stage's collision into one object (its package's name ends in `BakedData`, named in the level): meshes, capsules, boxes,
  each with a physical material. It is what the car drives on; the drawn meshes are not used.
- A capsule's axis is its own y, and `Length` leaves out the round ends. Read along z, trunks lay across the road.
- A collider whose points are nearly all more than 3 m under other ground is dropped, unless it lies near the road's height (a tunnel).
- A material takes the RBR surface of its kind by name (`surface::id`). The game's own grip is not read.
- RBR's format numbers a cell's corners in 16 bits. An over-full cell is split (`rbr_btb::col`), so the dense collision keeps its shape.
- Rolled hay bales and barriers across the road are part of the stage. All six Touquet stages have one or two chicanes of bales that
  block the centre line, Tossa one of barriers (3.8 km into Tram Sud). The checks' driver stops at them; started again behind each,
  it reaches the finish on every one.

## Course

`course.rs`, `pacenotes.rs`.

- The road's centre is the level's `DMSplineComponent` with a width at each point. `RaceSector` actors are the gates: the first is the
  start, the last the finish, those between are splits.
- Calls are distances along the centre line, whose first point lies 50 to 350 m before the start gate, with the game's words (`Left3`,
  `Tightens`). The import counts them from the gate, as the stage's own line begins 50 m before it. Goesselsberg: each of 132 corner
  calls has a bend its way within 90 m; counted from the line's first point, 32 have none. Both games number corners by the gear, so
  the numbers carry over. Words RBR's codriver does not have are dropped.
- The six Touquet courses come out at the lengths its own stage list gives.

## People

- `CrowdSkeletalMeshComponent` and static figures (`M_MASTER_Character`, stored in a T-pose) become entries of `people.ini`, drawn as our own
  figures (`rbr_btb::people`). A figure looks along its +y. A skeletal mesh named `Marshal` is a marshal; with a camera animation, a
  photographer.
- The baked crowd spawners (`BC_CrowdSystemSpawnerBakedActor_C`) are not read: their class is not in the type map.

## Kits

`kit.rs`. Lousã ships as an installer that builds the level on the player's machine from its source form: `acrxs/stage-ir` version 2 of
ACR Extra Stages (MIT or Apache-2.0), with additions of its own. The import reads that form from the unpacked folder and runs none of
its programs.

- `work/acr/<specs>/<id>.json` names the stage, the level its installer makes and the build tool's arguments, `{root}` the kit's
  folder. The stage list comes from the registry container in the same kit. A variant is offered when its level is missing and a kit
  names it.
- `work/ir/<stage>/stage.json`: centre line, gates 2 m apart with widths, timing, calls, collision meshes with their surfaces. Metres, x
  east, y up, z south: `(x, y, z)` goes to `(x, -z, y)`.
- The settings (`.toml`) name the materials of terrain and road and how the road's coordinates run. `grass.json` places plants, trees and
  rocks (714,180 on Lousã), `people.json` the crowd, `render/vista.glb` the far hills, `render/banners.json` arches and flags.
- A kit's row in the stage list is copied from one of the game's stages, coordinates included. They are ignored and the country's own
  are used.
- Not drawn: tapes and their poles, stakes, the worn strip on the inside of bends, TV cameras, the start funnel, the service park. The
  road's coordinates stretch in tight bends.
- Lousã's terrain data is DGT lidar, CC BY 4.0. Its credits ask players not to pass on the built files.

## Loading

- The levels place their own grass, so `settings.ini` asks for none of ours (`[ReRbrGrass]` `whole_track=1` with no material marked,
  `notes/btb.md`). Ours covered the bare soil along the road and its field over 5.7 million ground triangles took 8.4 s to build.
- Camiers - Longvilliers at `ultra`, 1920x1080, with the picture (Radeon Navi 44): 28.9 s and 7.2 GB before, 21.0 s and 5.0 GB with the
  meshes read as flat lists, 11.5 s and 3.7 GB without our grass too. A frame's drawing went from 6.0 to 5.4 ms.
- Tossa Sud, the heaviest, by the same measure: its first frame after 77 s and 8.3 GB before, 32 s and 7.3 GB with both. A frame's
  drawing went from 8.8 to 7.9 ms. Another build ran beside part of it, so the times are rough.
- Golden hour and best light ask which suns reach the road (`rbr-render/src/sunlit.rs`). Each placed triangle was one entry there,
  about 50 bytes with its box: Tossa Nord has 968 million, which filled 31 GB and the swap, and the drive died with its terminal. The rays
  now go through one tree of boxes a model and a grid of the placements. 24 suns on Lebiez and Bernieulles reach the same shares of the road
  as before; the step went from 7.6 s and 5 GB to 0.5 s and 0.1 GB on Lebiez, and takes 1.1 s and 0.6 GB on Tossa Nord.

## Known gaps

- Mods built with ACR Extra Stages' newer releases draw their ground with a `ProceduralMeshComponent`. The level reader handles it, but
  no built one was at hand to try.
- What a mod leaves lying about is drawn as the game draws it. Goesselsberg has a block of grass 128 m up in the air near 5 km of its
  second half.
- Dry grass looks near black in a cloud's shade (Frencq - Widehem, 1 km: `SM_WildGrass02`, 4 % reflectance, stands down the middle of
  the lane). With every surface given one grey, grass has about the road's light in the sun and a tenth of it in the shade: `own_light`
  takes a plant's open sky twice, a rule for every stage since 2026-12-21.
- LivignoTestTrack01 is a circuit; the launcher does not offer it.
- Tossa's asset names and layout point to WRC Generations as the source. It is a fine stress test and stays out of our published
  pictures.
