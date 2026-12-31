# Game file formats

Each parser in `crates/rbr-formats/src/` shows its file's layout in its header, with what the game does with it and which words
have no known meaning; the crate's `lib.rs` lists the parsers. `tests/real_data.rs` and the files beside it read every file of the
retail install (`RBR_DATA`), `tests/rsf_data.rs` those of an RSF install (`RBR_RSF`). This note holds what spans several files or
crates. Everything is little-endian. Addresses are the 1.02 exe's; `HH` is 1.02's `HedgeHog3D.dll`. The tracing behind them is in
rbr-recomp's `notes/formats/`.

## Collision

The surface under a wheel comes from three files:

1. `.col` gives the triangle. It names two materials, holds per vertex a grid coordinate in each (a nibble, over 15), and in the
   word at `+6` a 5-bit value whose weighted mean over 31 blends the two.
2. `.mat` gives the grid: the first entry whose name has the stage's wear and wetness words, then the run the material names. The
   weighted coordinate picks one of the run's first 16 cells. The sampler never reads the other 240.
3. The cell is a surface id. The exe's table at 0x7caf38 names it, and the name is its key under `surface types` in
   `physics.lsp`. An id without `VALID` reads as 0, `Undefined`.

`.trk`, `.col` and the physics are z up; `.lbs` is y up, with y and z swapped.

## Stage geometry

Block `i`, object lane `i` and visibility cell `i` of an `.lbs` belong together (`rbr-render`'s `visibility.rs`). A block holds its
ground twice, near and far; a 1.02 capture's draws follow the rule at `Lod` (`rbr-render/src/stage/mesh.rs`). A vertex's layout
goes by the render slot, as the next section's first table has it. A texture's name becomes a file in `stage_textures`.

## Shaders and vertex layouts

Every stage vertex starts with its position (3 floats). The slots 1 to 4 do not occur in retail. The table is from
`g_vsFogDescs` (`ShaderManager.cpp`):

| Slot | VS / PS | Stride | Attributes after position | Textures |
|---|---|---|---|---|
| 0 | 9 / 0 | 0x10 | COLOR @12 | none |
| 5 | 12 `RLDoubleTexture` / 5 | 0x20 | COLOR @12, uv0 @16, uv1 @24 | t0, t1 diffuse |
| 6 | 16 `...Specular` / 6 | 0x38 | NORMAL @12, COLOR @24, uv0 @28, uv1 @36, spec uv @44, f32 @52 | + t2 specular |
| 7 | 13 `...Shadow` / 7 | 0x2c | COLOR @12, uv0 @16, uv1 @24, shadow uv @32, f32 @40 (unread) | + t2 shadow |
| 8 | 17 `...SpecularShadow` / 8 | 0x44 | as 6, shadow uv @56, f32 @64 (unread) | + t2 specular, t3 shadow |
| lane | 19 `RLSingleTextureSway` | 36 | COLOR @12, uv @16, sway `{amplitude, freq, phase}` @24 | t0 |

- Pixel: `lerp(vcol * t0, vcol * t1, t1.a * vcol.a)`, times the shadow map's red on 7 and 8. The vertex colour is baked light.
- State: opaque, back faces culled (CCW), samplers wrap. Object lanes: alpha test above 60/255, no blend, z write; the `kind`
  byte's bits are 0x01 no culling, 0x10 and 0x40 clamp and mirror U, 0x20 and 0x80 clamp and mirror V.
- Mip LOD bias: -3 on draw list 1 (`MipMapBias` in `TrackSettings.ini`) and on a car's diffuse.
- Camera: D3D left-handed projection, y up.

Car vertices are position, normal, uv (`TEXCOORD0`) and damage weight (`TEXCOORD1.x`). `CShaderCarBase::Load` (HH 0x1007b3e0)
binds the material's diffuse to t0; the class, from `FaceBlock<N>_Shader`, picks the rest:

| Class | Shader files | t1 | t2 | t3 |
|---|---|---|---|---|
| `CarPaint` | `CarPaint1` | reflection cube | `Dirt` | `Scrape` |
| `CarPaintInt` | `CarPaintInternal` | cube | `InternalScrape` | |
| `CarPlastic` | `CarPlastic` | cube (unread) | | |
| `CarRim`, `CarLight` | `CarRim` | cube (unread) | `Gloss` | |
| `CarGlass` | `CarGlass` | cube | | |
| `CarIntGlass` | `General/CarGlassInternal` | | | |
| `CarTexture`, `CarTire` | `CarTexture` | `Dirt`/`TireDirt` | | |

`CarTextureNoDirt` and `CarColor*` use t0 alone. The shaders are the 1.02 patch's: a file in `RBR_PATCH` wins over the install's.

## Cars

`Cars/Cars.ini` names a car's files; its index picks the physics folder and the setup's name (`CAR_FOLDERS` in `rbr-gameplay`'s
`setup.rs`) and the tyres (`tyre_brand` in `rbr-standalone`'s `boot`).

| File | Holds |
|---|---|
| `<car>.sgc` | the model: parts, helpers, collision |
| `<car>.ini` | cameras (`Cam_*`), points (`Point_*`), and per part its faces' shader classes and materials |
| `<car>_settings.ini` | the lamps (`[LightN]`) |
| `<car>_shaders.ini` | each material's bitmaps, and the texture set that gives their paths |
| `<car>_shader_settings_clear.ini`, `_overcast.ini` | lighting constants per shader class; we read the clear one |
| `<car>_personal.ini` | RSF: the player's own `Cam_*` |
| `<car>_gauges.ini` | ours: moving needles (`car_gauges`) |
| `<texture>_glow.dds` | ours: what glows at night on the texture beside it (alpha; `rbr-render`'s `car/files.rs`) |

## Car models

- A mesh's vertices go to `F * L * v`: `F` the chained world matrices (`sgc::chained_worlds`), `L` its transform block
  (`rbr-render`'s `coords::part_to_car`). The root adds nothing, so the origin is the rear axle.
- The front is `-z`, up `+y`, left `+x`.
- A part with a mirrored matrix keeps its triangles, and the side the game culls turns with it. Community models rely on it.
- LocoMotion.dll reads two more record kinds of a `.sgc`: 18/0, the node table, and 6/21, `<node>::PRS`, the rest matrix.

## Physics scripts

A car is built from three sets of `.lsp` files (`rbr-physics/src/load`):

- the definition: `physics.lsp`, `common.lsp`, `<surface>.lsp`, a later file winning per key;
- the options: `<brand>/tyres.lsp`, `r_<surface>.lsp`;
- the setup: `setups/d_<surface>.lsp`.

What a key is and where its value goes: [`data/physics-lsp-fields.md`](../data/physics-lsp-fields.md) and `lsp_keys.rs`; NGP's own
keys: [`data/ngp-lsp-keys.md`](../data/ngp-lsp-keys.md). How the exe cuts the text: `lsp.rs`. With no game files the world's part
of `physics.lsp` comes from `world_tables.rs`.

## Audio

`Root/audio.dat` holds the 1.02 sounds. Only the rally school's speech is played from it (`Audio\RS\ENG\<id>.ogg`).

Community cars bring FMOD Studio banks, `AudioFMOD/<audio>.bank` with a `.strings.bank`; Assetto Corsa's cars have
`sfx/<car>.bank`, named from `GUIDs.txt` instead (`fmod.rs`). A recording names its Vorbis setup header by CRC; the headers are in
`crates/rbr-sound/data/fsb-vorbis/`.

## RSF cars

RallySimFans races every chosen car in slot 5: it copies the pack over `Physics/s_i2003/` and rewrites `[Car05]`. ReRBR reads the
pack where it lies (`car_pack`) and writes nothing. The slot leaves these traces:

- Pirelli tyres, the game's brand for slot 5; the packs have no tyre file.
- The car number 5 in the game's own records and in NGP's `_Car5` keys.
- `s_i2003` in an RSF install's `physics.rbz` is the car picked last, so the launcher hides the retail slot 5 beside RSF's cars.

A car-parts option (`carparts/<option>/`, or a bare folder beside the model) holds `.ini` files that replace the model's; none
changes the physics. RSF's picker copies them over the model. ReRBR merges the light ones in memory when the stage is dark enough
for lamps (`rsf::night_options`).

RSF encrypts some files (they start `01 a0 00 00`, an `.ini` `01 a1 00 00`). ReRBR never decrypts them: a car or stage that needs
one is listed as unavailable.

## RSF stages

A stage is a folder `Maps/<id>-<name>/`; `rsf::stages` has its files. What to expect of them:

- A variant (`track-<id>_<letter>`) can be missing or encrypted while the others play. 162 of the 443 stage folders of one full
  install hold an encrypted file.
- A folder with `TrackSettings<id>.ini` alone is a stage RSF has not downloaded.
- `TextureFilenameMap<id>.ini` also holds requests of sibling stages, and sends some into another stage's archive.
- 47 stages with a base track ship their ground textures in fewer wears than the game has, and the base's atlas is laid out
  otherwise. `Stage::load_textures` (`rbr-render`'s `stage/textures.rs`) handles both; tests cover 176 and 245.

## Decisions

| Choice | Why |
|---|---|
| RSF's ghosts (`.gch`) are not read; the launcher keeps its own in the game's `.ghc` format | The owner's choice |
| A light option with several equal variants takes the first by folder name | The owner's choice; nothing in the files ranks them |
| A stage's textures are looked up in all of its own weathers and wears before the base track's | 245's snow variant drew the base's summer ground otherwise. RSF's own order is not traced |

## Open points

- The game's car shader constants (`c41`, `c67`, `c68`, `c90`, the dirt colour `c3`) have no traced source.
- RSF's plugin is not traced: how it looks up textures, and whether it reads `<car>_personal.ini` when it loads a car.
- What draws from slots 1 to 4 of an `.lbs` is unknown; no retail file uses them.
