# DiRT Rally stages

`rbr-dirt-rally` turns the stages of an installed DiRT Rally or DiRT Rally 2.0 into [BTB stages](btb.md), on the writer it
shares with the other converters (`rbr-btb-writer`). `rbr-dirt-rally --help` has the commands, and `dr-conversion.json` in a
stage's folder says what was read. Each file's layout, each shader's reading and what they were checked against are in the
comments of their modules; this note holds what spans them.

Checked on an install of each game: all 72 rally routes, the rallycross venues and Pikes Peak of DiRT Rally in its Linux
port (Feral's loose files), the 172 routes of DiRT Rally 2.0. How the Windows release of the first lays its files out is not
checked. The tests read them where `RBR_DIRT_RALLY` and `RBR_DIRT_RALLY_2` name the game folders.

## How it works

- An area (`ghymno_rally_01`) is one world that its six routes share: 0 and 1 the long stage both ways, 2 to 5 its halves.
  Terrain and textures are the area's, the course, props and collision the route's. A route's `routesplit.pssg` holds its
  near ground where the area has one (Greece); else all of it is in the area's `tracksplit.pssg`.
- The road line is the AI's, its heights the collision's, and the marks along it the progress gates' (`import::onto_ground`).
- The props that stop a car are those the game's data lets neither break nor give way, less bushes and saplings
  (`objects::Entity::solid`).
- Neither game states a grip, so a surface code takes the RBR surface of its kind, a gravel by the depth of its loose layer
  (`surface`). Ids of snow and water are depths: they stay the same in the wet.
- The near ground is drawn as the game blends it, by the renderer's `ReRbrLayer*` keys
  ([btb.md](btb.md#keys-of-our-own), `shade`); the hills are baked (`vista`). Grass grows where `grass.grs` says, as a cover
  map.
- The pace notes are the codriver's own calls put at the corners they name (`pacenotes`); a route without calls has those
  the line gives.
- The look is held against frames of the games' play and the Steam store's pictures. The Assetto Corsa ports of these
  stages (`dr_greece`, `dr_sweed`, `wales_dr`, `onin`) are somebody's rips, no reference.

## Launcher import

- The player names the game folder: nothing is searched for, and it is asked anew each time (the owner's choice).
- Offered are the rally routes and two sections of Pikes Peak. Rallycross circuits convert and are not offered; the full
  climb and its third section have a hole in the road (`listing::PIKES_PEAK_OFFERED`).
- A stage takes 0.4 to 0.9 GB. Its picture is a render of ours (`rbr_btb_writer::preview`), as the games' own menu pictures
  are not in the install.

## Decisions

| Choice | Why | What would change it |
| --- | --- | --- |
| A telegraph pole or a sign that breaks in the game (`bHeavy`) stops nothing | Our props do not break | Props that give way |
| Bushes are told by their names | Their shape does not tell: `fra_bush_large` reads like `fra_tree_rockbank`, and palms are bushier than either | |
| Trees keep their model to 500 m where a view can hold it, then the game's billboard | Nearer, Turini's billboards read darker than its needles | The billboards lit as the models |
| Rock beside a gravel road is coarse gravel | As the tarmac class the second game files it under, a verge would grip like a road | |
| Half the colour of the second game's palette, all of its tone | It turns our shade purple (`grade::DR2_CHROMA`) | A warmer sky light |
| No palette on Greece's first areas, a trim of the exposure in Germany's | The first turns our road pink, the second leaves it too bright. Both name an area in the code | One rule from the areas' own light |
| No map of wet patches | `TWetMask` is a tiling noise of blobs, not a map of places | |

## Looks that are the source's

Panzerplatte's first road is light concrete (`Concblock`); Ouninpohja's birch trunks are a pale grey; the black signs of
Pikes Peak are the signs' backs. The rock face at 3 km of Turini is dark because our sun stands elsewhere than the game's.

## Open points

- The sun's direction. `lighting_day.xml` has `rotationangle` and `heightangle` (Greece 30 and 45, Finland -90 and 45), but
  what its zero is could not be read: the day lightmaps hold occlusion, not the sun (correlation with the ground's slope
  0.05 to 0.3, its peak elsewhere in each area), and no sky holds a sun's disc. `shadow_map_day.clm` or a picture with a
  known camera and shadow would settle it.
- What the classes of `grass.grs` mean, its types' counts and scales and its tint are unread; how densely tufts stand is a
  guess from pictures.
- Not drawn or read: cloth, `ornaments.bin`, a decal's occlusion map, the skies (`tracks/generic/skies`), the ambient light
  files, the sponsors' tints. Which sponsor fills a pack is a guess (`texture::Library`).
- Of the terrain shaders only the road's height blend is read; the others mix by the plain weights.
- The joker lap of a rallycross venue: a circuit has one line. Höljes and Hell are part gravel and drive on tarmac tyres.
- The walls of `barrierlines.cqtc` and `boundarylines.cqtc` (filled at Turini, Panzerplatte and the rallycross venues).
- Not heard or driven: the pace notes by ear, the second game's gravel against an RSF stage's.
