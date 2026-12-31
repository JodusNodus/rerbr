# Assetto Corsa tracks

`rbr-ac-tracks` turns an Assetto Corsa track the player has installed into a [BTB stage](btb.md), on the writer it shares
with the other converters (`rbr-btb-writer`). `rbr-ac-tracks ac --help` has the options, `docs/assetto-tracks.md` is the
player's page, and `ac-conversion.json` in a stage's folder says what was read, repaired and left out. Each reader's and
shader's own rules are in the comments of `src/assetto`; this note holds what spans them.

## How it works

- What AC draws and what it collides with are different meshes, often in different KN5s. A mesh whose name starts with a
  number (`1ROAD230`, `01 WALL gr`) collides, whatever its active flag; any other mesh collides with nothing in AC either.
  So neither a name nor a material says which drawn mesh is the road: the renderer finds it from the collision under each
  vertex ([btb.md](btb.md#ground-and-road)).
- Colours follow AC's compiled shaders (`system/shaders/win/*_ps.fxo`, disassembled with vkd3d-compiler). A
  `ksMultilayer*` ground is written twice: its own textures and numbers, which our renderer sums per pixel, and one baked
  texture for a reader without those keys.
- `FRICTION` picks a tarmac, gravel, dirt or grass of its class. RBR has nothing between its poorest dry tarmac (0.91 of
  the best) and its best gravel (0.69). One tyre serves the whole stage, so on a mixed one the smaller part is driven on
  the wrong tyre.
- Only a surface CSP marks as `ICE` becomes snow by itself. For a snow track name the ids: RSF's snow BTB stages use 117
  and 103 most, and DiRT Rally's Sweden (`dr_sweed`, declared gravel) takes `--surface ROAD=117 --surface EDGE=102
  --surface OUT=103`.
- `AC_Joux_Verte_SS7_2020_reverse`, which a reference shot and the weather sheets use, is
  `rbr-ac-tracks ac --track <joux_verte_2020_2024> --layout joux_verte_SS7_2020 --name AC_Joux_Verte_SS7_2020_reverse
  --reverse-ai`.

## Grass (CSP's GrassFX)

`csp::grass_fx` carries `[GRASS_FX]` over as `ReRbrGrass` keys ([btb.md](btb.md#keys-of-our-own)); `rbr-render/src/grass.rs`
grows it. What CSP does was measured on its own pictures: AC under Proton at our camera places, grass on and off
(`cfg/extension/grass_fx.ini` `[BASIC] ENABLED`), its `QUALITY` Medium; ours at a fixed exposure (`RBR_METER_EV=11`) and
CSP's sun (`RBR_SUN_AT`). A track without geotags gets CSP's fallback sun, that of 0 N 139.7 E.

- Share of the frame its grass covers: Prunières 0.10, Sa Calobra 0.08, Gabiria 0.06, Roure 0.01. Blue over green 0.70 to
  0.79.
- Its grass stands 0.3 to 0.4 m high at `SHAPE_SIZE` 9.5 and 6.5, 0.25 m at 3. Its cover grows with the size (0.010, 0.036
  and 0.088 of the frame at 1, 4 and 10 on Joux Verte); ours keeps its cover.
- Blades of pure green in the atlas take the ground's colour, their green the brightness; other texels keep their own.
- At its cover and sizes our clumps stand apart as tufts over the dark ground. Ours are smaller, closer and four times the
  cover, so that they read as a field: judged by eye on 13 views of five stages.
- Not carried over: `SHAPE_TIDY`, `SHAPE_CUT`, `SHAPE_WIDTH`, an adjustment's local area (`GrassFX_ExtraArea`) and `FADE`.

## Decisions

| Choice | Why | What would change it |
| --- | --- | --- |
| Clear air as a photograph of Joux Verte's mountain (123, 129, 143): ours is (108, 117, 126) | CSP's distance is a deep blue, (95, 111, 175): a look | Another photograph |
| A detail normal map (`txNormalDetail` of `*_NMDetail`) is not drawn | At chase distance it moved the frame by 0.1 to 4.5 of 255, for 100 MB of textures on Roure | A view from closer to the road |
| CSP's vertex occlusion (`.vao-patch`) and the KN5's own are not read | The first moved the frame by 0.1 to 1.9 of 255, as it agrees with our sky occlusion; none of 589 installed KN5s has the second | |
| Decals on the road, and pads drawn over ground that does not collide as tarmac, take no sheen | The sheen goes by the collision under the mesh. Roure has such places at 5 and 6.5 km | |

## Looks that are the source's

Cliffs stretched at their base by their own UVs (Porto–Piana, Puech Arnal, La Bollène's tunnel); world-space detail smeared
down steep verges; Porto–Piana's colourful rocks (a satellite photo repeated every 5 m); Puech Arnal's flat grass strips with
a hard edge along the verges; Glava Zete's feather banners, mirrored; Ebisu and the `ek_*` tracks in flat colours, as their
textures are one-pixel stubs.

## Open points

- Porto–Piana and Peyregrosse–Mandagout: the autopilot leaves the road near 8.34 and 11.17 km, also at 8 m/s in the dry,
  while `probe` finds no hole. A person's drive would show whether the collision is at fault.
- Not converting: `la_canyons` and `pacific_coast_hwy` (damaged in the install it was tried on), `ek_hakone_turnpike` (more
  than the 1024 collision cells the step has room for), and layouts without a start gate or with one far off the AI line
  (`ek_usui_circuit`, `haruna`, `ks_drag`, `santa_monica_mtns`, `simtraxx_drazgose`). A track whose only AI line is
  `_fast_lane.ai`, which AC ignores, has no driveline.
- What CSP's `MASK_MIN_LUMINANCE` reads is unknown. It cuts half of Joux Verte's banks, whose texture passes it at 96 %.
  Texture times `ksDiffuse` fits Joux Verte and Sa Calobra but not Akina, and the sun plays no part.
- Prunières: our grass is paler than CSP's, with dark ground at the near verge, and CSP has the white edge line a metre
  inside the asphalt where ours has it at the grass.
- CSP trees: that `WIDTH` is a tree's full width, what `BRIGHTNESS` does and the winding of a `.mesh` are unchecked against
  AC. Not read: `LOD_1` and `LOD_2` (AC draws `LOD_0` only to 20 or 25 m on Roure and St Laurent), `NORMALS`, `LEAVES`,
  `FAKE_SHADOW`.
- CSP features not read: conditional `[MATERIAL_ADJUSTMENT]` and `[MESH_ADJUSTMENT]`, `[SHADER_REPLACEMENT]` (water),
  `[WRAP_MESHES]`, `[ANIMATED]`, `[SPECTATORS]`, `[LIGHT_SERIES]`, `[PARTICLES_FX]`, `[RAIN_FX]`, scripts.
