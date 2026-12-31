# BTB stages

BTB (Bob's Track Builder) stages are the folders in `RX_CONTENT/Tracks/` of a RallySimFans install, which its plugin
`rbr_rx.dll` plays; the player's own and the converted ones are in the player's `tracks/`. `crates/rbr-btb` reads them and
builds what the game loads, `rbr-btb-writer` writes them for the converters. A file's layout and its odd cases are in its
module's comments (`track`, `classic`, `col`, `ksh`, `xfile`, `xform`); this note holds what spans them.

The builders give the plugin's own bytes: `trk`, `mat`, `dls`, `lbs`, `col` and `ksh` equal every `CACHE/` file the plugin
left in an install (19 of 72 folders), one of them built under Wine (`crates/rbr-btb/tests`). A cache older than its
sources is no reference (`Track::source_newer_than_cache`).

## Playing

- The plugin makes the game load retail map 41, variant M, and swaps only `Maps\track-41_M.{lbs,dls,col,trk,mat}` for the
  stage's (hooks on the file opener at 0x401c28, 0x46a481 and 0x49f433; the map number forced at the track start,
  `10003c40(0x1660804, 0x29)`). All else stays map 41's: fences, `.ini`, particles, weather rows, ghosts and times.
- In ReRBR it is a stage of its own (`rbr_btb::stage`). Its number is its RSF id (`ids`), else one from the folder's name
  above a million (`rbr-launcher/src/btb.rs`), and its records and ghosts are kept under it as a community stage's are.
  `prepare` writes its files to `<files>/btb/<folder>/` and keeps them until the track folder changes.
- Spray, dust and skid marks are the built-in ones by surface: `particles` in `track.ini` is not read.
- It borrows map 41's weather rows, wind, fence posts and characters (`SKY_MAP`, `RETAIL`). Its surface is `track.ini`'s
  `physics`. Its place, which gives the sun and the climate, is its own: `latitude` and `longitude`, else the country
  (`countrycode`, else RSF's stage list).
- `rbr-standalone --btb 41` drives a prepared stage; `--stage pad-<name>` a flat pad of one material (`rbr_btb::pad`).
- To check a converted stage: `rbr-ac-tracks prepare` and `probe` (holes, steps and creases under both wheel tracks),
  `scripts/btb-autopilot.py` (whether it can be driven to the finish) and `scripts/btb-shots.py` (pictures along the road).

## Collision

- `CollisionModel=0` objects are the ground mesh (`col`), 1 and 2 are boxes with placements (`ksh`).
- `col::build` differs from the plugin's file in one thing: a closed solid wound inside out is turned round
  (`inside_out`). A face collides on its front alone, so a tree or a box wound that way stops nothing.
- A cell's triangles name its corners in 16 bits. The plugin lists three corners a triangle, so a cell of more than 21,845
  wraps and collides wrongly (Le barrage des gorges, Ulu Karagita); that is kept. A stage with any `CollisionOnly` object
  is a converted one: its full cells list each corner once, and a region too large even so is split further.
- Wine's and Windows' D3DX round differently and give different caches. ReRBR builds the Windows one (`D3dx`).

## Drawing

`rbr_btb::scene` gives meshes, materials and placements in the stage's frame, `rbr-render/src/stage/btb.rs` makes the
[renderer's](renderer.md) stage of them. The `BTB_*` effects, from the `.fx` sources in a track's `FX/`, are described at
`scene::Effect` and `scene::Technique`.

| Of BTB's | Drawn |
| --- | --- |
| Diffuse, lerp, `Up`, both sides of a face | As the effect does, in our light. The lerp's weight is multiplied by the second texture's alpha as well, which BTB's is not |
| `Transparent` | By the texture's own alpha: glass and flags in BTB's two passes, leaves and grass as one alpha test, an opaque one solid |
| `Bump`, `Specular` (1,412 and 778 materials of 72 folders) | Only under our lighting. The normal is read in the frame of its UVs on the screen, not the mesh's tangents, and not where the lerp holds another UV set |
| `MultiplyAdd` | Its diffuse alone |
| `LODIn`, `LODOut` | By 128 m cell in steps of 50 m, 1.5 times as far |
| `BTB_Sky` (7 meshes in two tracks), a material without a section | Not drawn |
| A sky dome as an ordinary object (43 of 72 folders) | Told by passing 50 m over the driveline (`sky_dome`), and left out of shadows, occlusion and, under our lighting, the picture |

An object with `ReRbrInstanced=1` is stored once and drawn per placement; on a stage where none asks, every object of 8 or
more placements is (`RBR_BTB_INSTANCE`). `RBR_LOAD_PHASES=1` times a load.

## Ground and road

- The near ground (detail, wet film, grass) is the opaque draws of `CollisionModel=0` objects. A converted stage draws none
  of its collision, so there a placement is ground when over half of up to 64 of its triangles lie within 0.25 m of the
  collision (`btb::on_ground`).
- Surfaces do not tell a BTB road from its fields: Cueva Santa's are `Tarmac_Fine_Covered`, and so is most of Coll de la
  Teixeta converted. The road is what shows a texture lying under the driveline (`puddles::roads`): a road's texture is
  under 0.29 to 0.99 of the line's points it lies within 10 m of, the ground's beside it 0.02 to 0.06.
- One texture may hold the road and its verges (Bareyo), so each triangle keeps its own surface's share of the film.

## Keys of our own

The plugin ignores them, and a reader without them still draws and drives the stage. `rbr_btb::track` and
`rbr_btb::scene` read them, with the units and defaults at each field. Write whole numbers with a point too: `1,1` reads
as 1.1.

| File | Key | What it does |
| --- | --- | --- |
| `track.ini` `[INFO]` | `circuit`, `free_roam` | A closed line played as laps or untimed (`TrackInfo::circuit`) |
| | `latitude`, `longitude` | The stage's place |
| | `weather_good`, `weather_bad` | The map 41 rows its good and bad weathers start with |
| `settings.ini` `[ReRbrAir]` | `mist`, `sky_tint`, `north`, `saturation`, `exposure`, `sun_tint`, `sun_stops`, `grade`, `clouds`, `clock`, `day` | The stage's own look, on top of the weather's (`track::Air`) |
| `settings.ini` `[ReRbrGrass]`, `[ReRbrGrass<n>]` | `texture`, `grid`, `group<n>_piece<m>`, `luminance`, `mask`, `cover`, `tint`, `whole_track` ... | The grass and its profiles (`track::GrassFx`) |
| `mat.ini` `[MAP<i>]` | `damp<j>`, `wet<j>` | The map's surfaces in damp and in wet weather |
| `objectlist.ini` | `CollisionOnly` | An undrawn object's faces still collide |
| | `SunCascades=0` | No shadow in the sun's near cascades |
| | `ReRbrInstanced` | Stored once, drawn per placement |
| `materials.ini` | `ReRbrEffect` | The effect drawn in place of `effectName`, every input on UV set 0 |
| | `ReRbrBumpScale`, `ReRbrBumpUv` | Where the normal map is read |
| | `ReRbrLight` | Factors on the sky's and on the sun's light |
| | `ReRbrSheen` | A dry road's sheen |
| | `ReRbrWater` | Flowing water. What a wheel meets is the collision's surface (157, `Water_Surface`) |
| | `ReRbrOneSided`, `ReRbrMeasured` | Not seen from behind; colours not eased |
| | `ReRbrGrass`, `ReRbrGrassProfile` | The grass grows on it, or hides under it |
| | `ReRbrLayer*` | Four detail textures summed per pixel (`scene::Layers`) |
| `people.ini` | `[PEOPLE]` | People our own figures stand in for (`people::figures`) |
| `track-1_M.fnc` | | The stage's own fences (`stage::OWN_FENCES`) |

## Stages converted from Assetto Corsa Rally

- A stage from the import ReRBR had is whole in its folder (`ACR_*`, marked by `acr-conversion.json`), and the launcher
  labels it. It holds the game's assets, so it stays with the player who converted it.
- They alone have `ReRbrOneSided`, `ReRbrMeasured`, `ReRbrLayerRise` and `people.ini`: no other stage shows a fault in
  reading those.
- They are the heaviest BTB stages. Tossa Sud draws 288,000 mesh groups, and Tossa Nord's placements come to 968 million
  triangles, so nothing in a load may take room per placed triangle.

## Decisions

| Choice | Why | What would change it |
| --- | --- | --- |
| Map 41's fences and characters stay (the owner's) | A BTB stage looks and collides as under RSF | A stage with fences of its own has them |
| The converter does not mark its drawn ground (`Ground=1`) | An AC track collides with meshes of its own: marking what collides found 61 of Coll de la Teixeta's 1,721 drawn objects and none of its road | A source whose drawn meshes collide |
| No import from Assetto Corsa Rally (the owner's) | A mod holds only its road and ground and needs the installed game | A mod that stands by itself |

## Open points

- No drive under RSF is recorded to compare one here with; the plugin's files are the reference.
- `MultiplyAdd` terrain looks flat: the multiplier's and the additive's UV sets do not fit a draw's two textures.
- Whether the plugin measures `LODOut` to an object's centre or its box is unknown; ours is the centre.
- Terrain that lies mostly outside a converted stage's collision is not ground, so it has no grass, detail or film
  (Gunma's hillsides).
- The plants' and the grass's tests read no BC7 texture (`foliage::texels_at`).
- A cold driver cache makes the first load of a new set of pipelines take 45 s: ReRBR keeps no pipeline cache.
- Loading parses, expands and bakes each time. A package made ready for the GPU is estimated at 7 s for DiRT Rally's
  Finland, 5 s for its Greece and 3.6 s for Roure, with half the memory.
