# DiRT Rally conversion

DiRT Rally (2015, Codemasters' EGO engine) stages read from the player's own install and written as BTB stages, in
`crates/rbr-dirt-rally` (its readers stay in that crate; the BTB writing it shares with the Assetto Corsa converter is `crates/rbr-btb-writer`). The sample install is the Feral Linux port (Steam,
`steamapps/common/DiRT Rally/share/data`): loose files, gzip and plain formats, nothing encrypted but the game's own
`game.bin` and car physics. Whether the Windows release lays its files out the same is not checked. Findings from the
investigation of 2026-11-23 (`/tmp/dr-investigation/*.md` at the time); each still to be confirmed by the readers' tests.

## Install and routes

- DiRT Rally 2.0 (2026-11, `nefs.rs`, `install.rs`): the same tree inside NeFS 2.0 archives, read in place and never
  extracted: `locations/<country>__<area>.nefs` (40, header RSA-scrambled then AES-256-ECB, blocks AES when flag 2
  then raw deflate when flag 1, raw-stored when the stored size is the plain size; opened in 1 to 7 ms each, header
  only) holds `tracks/locations/<location>/<area>/route_<n>` with the same file names as DR1; `game/game.nefs`
  (plain header) holds the data-level files (`audio/materials.xml`, `tracks/sponsors/...`; no `postprocess/effects.xml`
  or `palettes.pssg`: the lighting/grade readers treat those as missing). 172 routes list from the archives: 156 rally
  (26 areas of 6), 12 rallycross, `usa/twin_peaks` 0 to 2 (only route_0's course reads, 3.60 km: listed, routes 1/2
  are not). Stage folders are `DR2_...` where DR1's are `DR_...`. Greece route_0's course reads at 9666.5 m, and its
  import fails at the same surface codes as the extracted copy's.
- Headless archives (`exe.rs`): `game/game.dat`, `game_1.dat`, `game_2.dat`, `game_2_1.dat` have no header of their own.
  Their NeFS 2.0 headers lie plain in `dirtrally2.exe` (4-byte aligned `NeFS`, version 0x20000: found by scanning, the
  data file named by the header's volume table); each one's writable tables (4 bytes an entry: volume, flags; then
  8 bytes a shared info) lie apart in the PE `.data` section, found by sliding over it until volume and flags,
  first duplicate and patched entry agree with the header's entries (ego.nefsedit's `NefsExeHeaderFinder`). All four
  open in 60 ms with the exe read; entries (files) 390, 2082, 144, 629; `Nefs::open_headless`. Data-level reads
  (`Install::read_data`, `list_data`) go `game.nefs`, `game_1.dat`, `game.dat`: `game_1.dat` holds
  `surface_materials.xml`, `language/language_*.lng`, `postprocess/dataset.xml`, `shaderpack`, 1965 streamed frontend
  textures (0.89 GB, every entry reads to size), and `postprocess/effects.xml` and `palettes.pssg` (the grade, below).
  Route and area files (`Route::read`, `has`, `names`) go `game_2_1.dat`, `game_2.dat`, then the location archive. The
  layers hold only `tracks/locations` files: `game_2_1` 629 (521 also in a location archive, 451 of them different, 70
  identical, 108 new such as `sponsor_grouping_*.xml`, `ornaments.xml`, 2 lighting files; 80 routes touched: `resetlines.cqtc`
  39, `route_objecttypes.pssg` 21, `route_patchup_ot.pssg` 19, `pfx.xml` 18, `ai_vehicle_track.xml` and
  `vehicle_track_progress_data.xml` 13, `track.vis` 12, `grids.pssg` 8, `ornaments.bin` 8, sound banks), `game_2` 144 (108
  all different from the location's, 36 new; 12 routes). The layers share no path with each other. Whether the game
  reads them in this order is not observed (prior art: acr-extrastages, `notes/references/README.md`).
- Names (`lng.rs`, `route::title`): `language/language_eng.lng` (`LNGT`, chunks `SIDA` pairs of key and text offsets,
  `SIDB` keys, `LNGB` UTF-8 texts; 12,597 keys) names every stage: `lng_<area>_route_<n>` (`Anodou Farmakas` is
  greece_rally_01 route_0). A DR2 title is the stage's name alone (the country is its own field, `route::country`):
  all 156 rally routes distinct. DR1 titles are still made from the folders.

- `tracks/locations/<location>/<area>/route_<n>`: 12 rally areas (two per location: Finland, France (Col de Turini),
  Germany, Greece, Sweden, Wales), each route_0..5; Pikes Peak (routes 0, 2, 4, 6), three rallycross venues (Höljes and Lydden Hill routes 0 to 2, Hell 0 and 1; see Rallycross below),
  `frontend` (no course). 94 route folders.
- Route roles, all 12 areas (start and finish positions, codriver `_fwd`/`_rvs` names): 0 long forward, 1 long reverse,
  2/3 first half forward/reverse, 4/5 second half forward/reverse. Stage names are not on disk ([Names and pacenotes](#names-and-pacenotes-2026-11-25)).
- An area is one world its routes share: `routesplit.pssg` and `terrain_lm_day.pssg` are byte identical across
  ghymno_rally_01's six routes; objects (`objects.ens`, `route_objects.pssg`), trees, collision and course differ.

## Formats

- PSSG (PhyreEngine): gzip around a big-endian node tree; schema of node and attribute names, then nodes
  `id, size, attribute size`, attributes, children or a payload. `route_objecttypes.pssg` and `objects.ens` are plain XML.
- Codemasters binary XML (`1a 22 52 72`, "Rr): string blob, offsets, element records `[name, text, attribute count,
  first, child count, first]`, attribute pairs; numbers are text. `progress_track.xml`, `ai_track.xml`, codriver files.
- JPAK (`track.jpk`): little-endian table of uncompressed entries, one `.vcqtc` collision quadtree cell each (1883 on
  ghymno_rally_01 route_0), named by its quadtree address. A triangle crossing cells is in each, quantised over each
  box: 815,180 stored, 710,212 distinct to 1 cm (Greece route_0); up to 21 copies on Col de Turini. Nine or more
  copies made the BTB collision split recurse without end, so `collision::read` keeps one.

## Frame

- Right handed, y up, metres, world space for terrain: gate crossings lie on the drawn terrain to 0.24 m (Greece, 838
  gates) and 0.31 m (Finland, 1014); a gate's `left` is up × forward. Converted as `(x, -z, y)` (`frame.rs`).

## Drawn world

- Greece: near terrain and road in `route_N/routesplit.pssg` (about 2.0 M drawn triangles), vista and all terrain
  textures in the area's `tracksplit.pssg`. Finland has no routesplit: all terrain (about 4.5 M) is in tracksplit.
- `*BATCH*` nodes are position-only copies of the drawn tiers (same triangle counts): skipped.
- Textures are DXT1 and DXT5. `objectstextures.pssg`, `route_objectstextures.pssg` and tracksplit's lightmaps are 4x4
  placeholders: the real ones are in `patchup_ot.pssg`, `route_patchup_ot.pssg` and `route_N/terrain_lm_<time>.pssg`.
- Props (`objects.rs`): `objects.ens` instances (row-major 4x4, translation last) name a `TEMPLATEENTITYREFERENCE`
  (`route_objecttypes.pssg#x.max`); each `TEMPLATESUBENTITY`'s renderable names a node of `objects.pssg`,
  `route_objects.pssg` or `trees.pssg`. Only the `default` renderable draws (the `damage` ones are the broken pieces).
  A `ROOTNODE` holds the same geometry three times: under `lod` nodes (the visible level 0, with the trees' billboard
  and shadow quads, shaders `*billboard*`, left out), under `default` and `damage` (physics): `mesh::types` takes the `lod`
  ones and indexes every node id under the root. Every instance of Greece and Finland route_0 resolves.
- Trees (`trees.rs`): `trees.bin` layout in the module's header (types with local box and name, items of 80 bytes: type,
  3x3 with scale, position). Placed on the collision surface within 9 cm median (97 % within 1.5 m on Greece, the rest
  slope). The `*_dist_*` types are 500 m tiles of far trees (~100 triangles each, centred in the air). `objects.ens`
  also lists the physical trees: every tree-model instance of Greece route_0 (11252) and all but 3 of Finland's (14166)
  lies within 1.5 m of a `trees.bin` item, so they are drawn once, by `trees.bin`. Finland's header counts 3 more items
  than its table holds; the table's own count is read.
- Drawn props (`import.rs`): placed with the instance matrix, drawn instanced (below). Materials split by draw range
  (100 m to 1 km by size, less for dense models, `*_dist_*` tiles 3 km). Alpha only for `foliage*`/`facing_foliage`/
  `treesheet*` (not trunk) and `*Blend*` shaders on DXT5: `Object_Emis`, `Object_Norm` and `Object_Stones` have DXT5
  with varying alpha as a mask, not transparency. Trees hold no intermediate level: a root has `_x0` (2 to 3.9 k
  triangles for the big conifers, bare trees and birches), `_x2` (the far billboard, `foliage_billboard.fx`, 2
  triangles: its vertices all sit at one centre and `uv2` is each corner's offset, right and up, in metres; the atlas
  holds 8 views of the tree, one per 512 px column) and `_xs` (shadow quad). Only `objects.pssg` and
  `route_objects.pssg` have `LODRENDERINSTANCES`, and their props are small.
- Instanced (`import::Placer::finish`, `stage.rs`): a prop or tree type is written once per material, range and
  mirroring in its own space (`dr_<n>.x`), its placements in one `dr_x<n>.xform` per type and range, the objects
  `ReRbrInstanced=1`, `CollisionModel=-1`, `Visible=1`, `LODIn=0`, `LODOut=range`. The matrix is DiRT Rally's `M` as
  `F M F` with `F = diag(1, 1, -1)` (`import::xform`; the mesh's axes are `(x, y, -z)` of DiRT Rally's), translation
  `F t` less the stage origin; a mirrored placement (negative determinant) is its own model wound the other way (the
  renderer does not flip the winding per instance). A test places a model and compares it with `bake` (1 mm, a turned,
  scaled, mirrored matrix). A range's single placement stays baked, as do the `*_dist_*` tiles. The range is
  `min(size * 100, 60000 / sqrt(triangles))` rounded up to `PROP_RANGES`; on Finland every tree lies within 340 m of the
  road, so raising the cost term to 150000 changes nothing (the same 67003 placements), and a frame costs the same as
  with the billboards (20 ms read back at 1280x720, everything on, with 32 M instanced triangles in the stage).
  The far level is the billboard, baked a pair per tree within 1 km of the road (4 triangles, so no instancing: it
  faces the road per placement; it needs `LODIn` = the model's range, `LODOut` 3 km: `Input::instanced.lod_in`).
  Leaf cards (`is_cards`) cannot turn to the road per placement in a shared model: each stored card is two cards
  crossed at 90 degrees about the type's vertical, each drawn from both sides (`import::model`); the shots show birch and
  olive crowns as full as the road-facing ones (`/tmp/dr-inst-look/*-after`). Baked singles keep the road-facing cards
  (`import::cards`, `facing`). Each type's `_x2` samples its own atlas (`<tree>_lod_d.tga`) and the near model its
  own `*_fo_d`/`*_tr_d`: both are autumn on Finland. The near leaves had been missing because `facing_foliage.fx` cards
  keep all four vertices at the card's centre with the corner offsets (right, up, metres) in the second `ST` stream
  (the billboards too) and the game's shader turns them to the camera: drawn as stored they were zero-area. The
  `*_facing` types (`treesheet_foliage_norm`, a whole tree or bush on one card) are the same trick: any mesh whose
  triangles all collapse to a point with offsets in the second stream is cards (`import::is_cards`).
  Finland route_0, before (baked models to 8 m, billboards past) and after: written 9.31 M triangles -> 4.70 M (terrain
  4.3 M; 348 models, 67003 placements, 32 M triangles if all were in view); stage folder 760 -> 644 MB; import 91 -> 72 s;
  viewer load 12 to 16 -> 8 to 11.5 s, peak RSS 2.9 to 3.1 -> 1.9 to 2.1 GB. Greece 4.86 M -> 2.40 M (14.6 M instanced),
  499 -> 440 MB, 33 -> 31 s, load 5.0 -> 3.1 s, 2.0 -> 1.3 GB. Germany panzerplatte 9.01 M -> 3.31 M (25.5 M instanced),
  662 -> 529 MB, 110 -> 88 s, load 7.0 -> 4.7 s, 3.7 -> 1.6 GB. Grass is done (below); not done: cloth, `ornaments.bin`;
  foliage is drawn one-sided as the BTB mesh is.

## Collision of props and trees, 2026-11-24

- Source: `route_objecttypes.pssg` gives each entity its physics hulls (`TEMPLATERIGIDBODYSHAPE` -> `TEMPLATESHAPEBOX/CYLINDER/CAPSULE/SPHERE/CONE`, its transform, a material `props="physparams.xml#sSolidTreeWood"`, and for some a `TEMPLATEBEHAVIOUR` with an impulse class). A `TEMPLATESUBENTITY` with `infMass="1"` drawn by a non-`damage` renderable is the intact prop; `infMass="0"` and `damage` ones are the pieces that fly off (`objects::shapes`).
- Solid (`objects::Shape::solid`): a hull with no impulse class (trees, `sStone` rocks and walls, houses, stumps, logs, fences, `core_barr_fence`, scaffolding, parked vehicles marked `sMetalSolid`) or `bArmco` (rails), unless its material is `*Vegetation` (bushes). Not solid: any hull with `bPhantom` (cones, tape poles), `bLightest`/`bLight`/`bMedium`/`bHeavy`/`bDefault` (signs, small fences, telegraph poles, movable rocks `sSpawnable*`, cars `core_estate`), and vegetation. Telegraph poles and `fin_sign_*` are `bHeavy`: they break in DR, so they stay non-solid here (one `solid()` line to change if wanted).
- Written (`solid::triangles`, `import::solid_props`): the hull at `shape matrix * instance matrix` as plain collision faces in the same tiles as the ground (no new objects, no BTB change): box 12 triangles, round hulls a prism (6 sides under 0.4 m radius, else 8; apex for cones; no foot cap on an upright one). Hulls whose top is under 0.3 m above the prop's origin (half-buried scrub rocks, 7200 of 8200 within 15 m on Greece) are left out. Trees come from `objects.ens` (all physical trees are listed there), not `trees.bin`. The 75 m collision corridor clips them as the ground.
- Collision triangles (before -> after): Greece 679,601 -> 744,165; Finland 1,557,326 -> 1,714,242; Hafren 1,253,583 -> 1,369,544; Col de Turini 887,446 -> 971,150. Largest cell 53,964 -> 47,016 (Greece), 59,331 -> 63,960 (Finland), 60,594 -> 64,293 (Hafren), 60,744 -> 63,645 (Turini) of 65,536: Finland, Hafren and Turini sit near the limit (the existing half-corridor retry covers a breach).
- Ray check (horizontal 2 m segment through the hull at 0.5 m above ground, within 15 m of the road, built col.col): Greece trunks 673/674 hit (268 hit before: slopes), rails 57/58 (1 before); Finland trunks 3825/3835 (60 before), rails 26/26 (0 before). Hull centres lie within 1 m of their drawn prop's bounds on all checked hulls (`solid_hulls_stand_on_their_drawn_props`).
- Autopilot (btb-autopilot, car 2) on Ghymno route_0: before and after both reach 5769 m of 9750 through both splits and leave the road at the same spot (gravel bank); no tree or rail hit before it.
- Not done: `barrierlines.cqtc` / `boundarylines.cqtc` (empty on Greece and Finland; non-empty on Turini, Panzerplatte, rallycross), cone and capsule axes unverified (few solid ones), vegetation stays walk-through. Bushes that took a tree's hull are not solid either (`Entity::solid`, below; DR1's `ger_tree_bush_01_*` is the same model).

### DiRT Rally 2.0 props and trees

- Props: instances name `route_objecttypes.pssg#<name>`; the `TEMPLATEENTITYREFERENCE` (`<name>` -> `#<name>.max`) is in `route_objecttypes.pssg` (`objects::resolve` reads the references of both files). Greece route_0: 18585 instances of 116 entities, all with a model; New Zealand 01: 23759 of 134.
- Bushes are never solid (`Entity::solid`): a bush/hedge/shrub-named entity's `sSolidTree*`/`sWood*` hull is left out. Every other bush of both games takes a `*Vegetation` hull and is driven through; the exceptions are `fra_bush_large_01_a/b/c` (trunk cylinder), `ger_tree_bush_01_a/b`, `gre_bush_round_01e` (low sphere r1.7) and `spn_hedge` (box, foliage only, no trunk mesh), whose foliage reaches the ground against a real tree's 2 m and up. `track.jpk` holds no bush triangles (no vegetation surface code on any of the 40 areas' route_0; its ray hits at bush centres are terrain). Route_0 written hulls before -> after: France 01 8430 -> 6634, France 02 8593 -> 7015, Germany 01 7433 -> 5583, Germany 02 7503 -> 5265, Greece 01 4555 -> 3385, Greece 02 9120 -> 8250, Spain 01 7030 -> 6976, Spain 02 9713 -> 9702; the other 18 rally areas unchanged. Real trunks (olive, peach, fern, fir), `gre_rock_scrub_*` rocks and planters stay solid. Geometry alone does not separate them: `fra_bush_large` (foliage p5 1.07 m, trunk radial 0.19 m) reads like `fra_tree_rockbank` (1.08 m, 0.31 m), while `spn_tree_palm` (p5 0.08 m) and `spn_pine_small` (0.76 m) are bushier than both yet carry a clear single trunk. A survey of every still-solid hull within 15 m of the road (Spain 01/02, spot Greece/Australia) found no other low bush: the lowest still-solid models are saplings and small trees with a trunk cylinder (`douglas_fir_05_d` 3.18 m, trunk r0.03; `swe_small_fir_b` 4.06 m; `spn_tree_palm` 4.19 m; `spn_pine_small` 5.53 m), and the screenshot scrub at Spain 01 3 km is `spn_tree_vine`/`spn_bush_*`/`spn_dry_bush_*`, already vegetation hulls. Keeping the name rule, extended to `_small` saplings drawn from `trees.pssg` (`spn_pine_small`, `swe_small_fir_*`: foliage from the ground, trunk r0.07–0.17; a `_small` hut from `objects.pssg` stays solid). Spain 01 written 6976 -> 6871, Spain 02 9702 -> 9542, Sweden 01 7508 -> 6925, Sweden 02 7752 -> 7059 (DR1 Vargasen likewise); all other areas unchanged.
- Solid rule unchanged in intent (`Shape::solid`): no impulse class or `bArmco`, not `*Vegetation`, not `sBalloon`. DR2 adds the impulse classes `bRubber`, `bHaybale`, `bDeformableRubber` (tyre walls, bales: give way, not solid) and materials `sWoodSolid`, `sMetalCar` (parked cars, solid with no class), `sArmco`, `sStone*`, `sSolidTree*`, `sLogWood`, `sConcrete`... Over the 40 areas' route_0, intact hulls: no class 280 `sMetal`, 203 `sWood`, 163 `sConcrete`, 128 `sMetalCar`, 109 `sStone`, 103 `sSolidTreeWood`... entities. Greece 4555 solid hulls (83,318 triangles, 3246 under 0.3 m, 11,373 not solid); New Zealand 8356 (145,782).
- `trees.bin` version 16: 72 byte header (box as two vec4, item count at 0x30, item table 0x3c = 72), 96 byte items (`u32 reference_id`, `u32 index`, 3x3 and position at +8 as DR1, tag at +72); no type table: the area's `trees_references.xml` gives `reference_id` -> `filename` (a `trees.pssg` root without ` Root`, same naming) and the box. Every `trees.bin` of the 40 areas: size = 72 + 96 x items, every reference resolves. Greece 13,970 items, New Zealand 42,623.
- Physical trees are listed in `objects.ens` too and `trees.bin` has each of them (Greece 13135/13135, NZ 19628/19628, Germany 02 8426/8426, Poland 01 21100/21100 within 1.5 m): drawn once by `trees.bin`, as DR1. Placements land on the collision (Greece 98 % within 1.5 m, median 0.09 m; New Zealand 91 %, median 0.18 m).

## Course

- `progress_track.xml`: 12 m gates every 12 m (`distance`, `left`, `right`, `crossing`), splits naming gates (start,
  times, finish). Stage length is finish minus start (ghymno_rally_01 route_0: 9666.5 m); the gates run on past both.
- `ai_track.xml`: road sections, `position` on the left edge, `normal` across, `right_track_limit` the width (inferred
  from the gates; to be confirmed on the mesh).
- The start grid (`grids.pssg`) lies on the start gate's crossing within 0.54 m on 79 of 84 rally routes; its matrix
  is rotated on eight, so the heading comes from the gates.
- Codriver `_data.xml`: calls at `distanceAlongTrack` with subcalls (type 1 left, 2 right, `angle` the corner's turn in
  degrees); the other types are in [Names and pacenotes](#names-and-pacenotes-2026-11-25).

## Names and pacenotes, 2026-11-25

Names. DiRT's stage names are in no readable file of the install: the frontend bundles (`b_language_def.pssg` holds
font and atlas data, `d_osd.pssg` materials), `debug/config.xml` (event table by folder name), the audio banks (hashed
event names) and every other loose file name only the folders; `game.bin` (407 MB) is encrypted from its first byte.
So the title is made from the folders: `Greece, Ghymno 1, long reverse` (`route::title`: country folder, area and its
number, part, direction); the stage folder (`DR_greece_ghymno_rally_01_route_1`) is unchanged (ids the launcher and
saves key on). Nothing of DiRT's text is kept.

Pacenotes. `pacenotes::notes` writes the stage's `pacenotes.ini` from the route's own `_codriver_1_pro_<n>_data.xml`
(reverse routes have their own file, same convention); a route without calls keeps the converter's notes graded from
the line (`notes/btb.md` "Generated pacenotes"). Rallycross has none.

- Distance. A call's `distanceAlongTrack` is metres from the start gate (line start + that), where the codriver
  speaks, ahead of the corner by a speed-dependent lead (matched calls, quartiles: Greece 45 to 100 m, Turini 40 to
  130, Panzerplatte 40 to 150, Vargasen 75 to 140, Hafren 55 to 140, Ouninpohja 100 to 180). A note's distance is
  where the corner begins. The corner subcalls of a route are aligned with its line's corners as a whole
  (`pacenotes::align`, order-preserving DP: each corner once, a skip costs 5, the other side 6): corners are bends of
  the 2.5 m line (heading rate over 20 m above 1/1000 m^-1, at least 5 degrees, cut at valleys under half the peak),
  plus runs over 60 m above 1/1500 that no bend covers (the fast flat corners; without them Ouninpohja 1 matches 81 %, with them and the pairs 98 %, greedy 68 %). A
  match costs its lead against the route's (3 s of the speed the line allows at the call, `pacenotes::speeds`, plus an
  offset and spread learned from the confident matches: the lead correlates 0.5 with that speed, and 3 s takes a route's
  lead spread from 30 to 26 m; start definitions and detector thresholds changed nothing), the log of turn over angle,
  and the side. With the side's cost lowered to 2, 99 % of matches still pick the call's side (82 % by the naive sign
  at the call). What no corner fits goes at the call plus that lead.
- Link 12 followed by the same side: one corner that tightens, not two (the pair's matched corners tighten more than
  single calls': tightest after 0.6 of the bend in 47 % against 28 %, first third 1.9 times the tightest radius
  against 1.3; the corner's turn is near the second angle, 40/53, 30/43, 65/78). One note, graded by the second angle,
  with the 1.02 tightens flag. This took the notes closer than 15 m from 362 to 38 of 5245.
  `rbr-dirt-rally pacenotes-eval` prints the match table over every rally route (before, after: matched 85 to 96 %,
  with the sides flipped 56 to 66 %, median |turn - angle| 9.6 to 9.1 degrees, p90 31 to 26).
- Subcall type 1 left, 2 right (checked: the sign agrees with the line's turn for 82 % of calls); `angle` is the turn
  in degrees (matched corners turn 17, 30, 46, 60, 75, 102, 166 on average for angles 15, 30, 40, 50, 65, 100, 140).
  DiRT's ladder is 15, 30, 40, 50, 65, 80, 100, 140, 180 (rarely measured values between). Bins to the 1.02 tags
  (left, right): up to 22.5 easy (5, 6), 35 fast (4, 7), 57.5 medium (3, 8), 72.5 K (2, 9), 120 90 (1, 10), over it
  hairpin (0, 11). The converter's crests and jumps (tags 16, 20, fitted on Luppis's: `notes/btb.md`; not its corners or flags) are added, except within 20 m of a corner note. A distance key (13) follows each note with 30 m or more before the next, as the converter's.
- Type 3: a distance call (alone between corner calls, `distanceLink` grows with the gap to the next corner: median 71 m
  for 3, 109 for 4, 140 for 5); covered by the distance keys. Type 6: the finish call (once per route, 38 to 343 m
  before the finish; the stage's finish key says it). The icon atlas of `b_osd_codriver_a.pssg` lists left/right 1 to 9,
  narrows, widens, water, tightens into, widens into, widens tightens into, stop, dont cut, distance, jump, into, care,
  and, dip, caution; no type table. Left out (no evidence which): types 5 (0 to 5 a route), 7, 8 (four, Hafren), 9, the
  modifiers A (1, 2, 3) and B (3), `distanceLink`, `delay`: none showed a signature on the line (crest or dip, width,
  corner length, tightening); type 9 calls have corners turning 0.67 of their angle (1.05 for plain ones), but they
  are mostly small angles, so it stays undecoded.
- Developer: `rbr-dirt-rally pacenotes ROUTE [--line]` lists each call, its subcalls, the note and the corner it went to.
  Unchecked by ear: no recorded drive of a DiRT stage, so no codriver render.

## Surfaces

- Collision cells name up to eight four-character codes (`DRT+`, `GVO+`, `SWD+`; `+` driven); `audio/materials.xml`'s
  closing comment lists them, `wet_materials_remap.xml` their wet codes. No grip value is readable, so codes map by
  kind (`surface.rs`): rock (`ROK`) is coarse gravel 49, never tarmac on a gravel stage; `DEFA` takes the stage's road.
- Snow, water and rough ids are depths, not weather: their `mat.ini` damp and wet rows repeat the dry id.
- Wet: routes carry weather variants of their baked light (`terrain_lm_{day,day_alt,night,wet}`, `buildings_lm_*`,
  `sky_*`, `shadow_map_*`, `ambient_sh_*`; areas `lighting_*.xml`, `ambientmaps_*`, `envmap_*`, `waterdefs_*`); Greece
  has no wet set. Road materials' `TWetMask` is `default_wetmap.tga` or, on Hafren, a 512² tiling noise of blobs (wet
  patches), not a placement map. ReRBR's own wet road (film, puddles, rain) already runs on the converted stages.
- `audio/materials.xml` gives each code a sound and a physics class: `CBW+` (Hafren's ford) is water over mud, 157.

## Conversion sweep (2026-11-23)

- All 72 rally routes convert (before props and shading, 9 to 34 s each). Physics by the codes under the course:
  Finland, Greece, UK gravel; Germany and Col de Turini 01 routes 0 to 3 and 02 tarmac; Sweden and Turini 01 routes
  4 and 5 snow. Panzerplatte 01 route_0 passes a cell's vertex limit (65538) at a 75 m collision corridor: such a cell
  is split further (`notes/btb.md`, "Collision").
- Driven headless (btb-autopilot): Ghymno 1 long ran 5.75 of 9.75 km through both splits, off at a gravel bank (GBK).

## Cross-checks

- Look: the Steam store page's official screenshots (app 310560, kept out of Git) show Finland in autumn (yellow
  birches, pines), Greece warm and dry (golden grass, olive scrub, hazy blue mountains), Sweden with snow-laden
  spruce over brown-grey icy gravel, Wales dark wet conifer plantations.

- Five AC ports (GabenHood's `onin`, `dr_greece` ladders and snakes, `wales_dr`, `dr_sweed`) are translations of
  `*_rally_01` route_0 (no rotation or scale, heights equal, about 1 m along the road). They are someone's rips of
  unknown method: a hint where ours differ, not a reference.

## Terrain shading (`shade.rs`), 2026-11-23

- The shaders (`terrain_road`, `_rockbank`, `_rock_d4`, `_edge_nm`, `_infield_nm`) sum up to four diffuse layers (vertex `Color`
  R, G, B the second to fourth weights, the first the rest; first-layer detail in `Map<N>UVScaleAndOffset`, 1 on every material read)
  times `TColourMap` and `TAmbientOcclusion`. Both maps lie on the second `ST` stream, a unique unwrap of a section's ground
  (15 sections and two specials on Greece, one atlas per lightmap name, shared by its materials); the layers lie on the first's `xy`
  (metres per unit 4 to 8 on roads and banks, tiling), `zw` unidentified. Compiled DXBC only (`shaderpack.pssg`): the blend is read
  from the data, not the code.
- Drawn by ReRBR's `ReRbrLayer*` with `ReRbrLayerUv=1` (2026-11-24, `shade.rs`, `notes/btb.md`): per section one BC7 diffuse (colour map over its covered texels' mean, 30% of its hue
  kept, times the lightmap over its bright texels' mean, 80% strength; DXT1 turned the smooth, nearly grey diffuse into magenta and green blotches on Greece's roads) at the atlas (UV set 0, the second `ST`
  stream, untransposed); each layer's texture is a detail at the first stream's `xy` (UV set 1, `Map<N>UVScaleAndOffset` of the first layer applied, the others relative to it); the weights are the
  vertex colour per pixel (R, G, B the second to fourth layers; sets 2 and 3), summed as the chain `mix(mix(mix(L1, L2, R), L3, G), L4, B)`, layers a material lacks weighing 0. The renderer's
  near-ground detail and steep-bank replacement are off on such draws. This replaced a mask (the weights rasterised in the atlas) with the details at `atlas * repeat` per island of the mesh,
  repeat classes, a world-space fallback, `collapsed` triangles, and `Layers::bake` (the steep-face first texture): all gone, a material is one draw. Still kept: `bridges` (triangles joining distant atlas
  islands keep the unshaded first-layer draw). A tile's layer uv is shifted by whole units that keep every layer's tiling (`shade::period`), `f32` at kilometres. The normal map is the dominant layer's at the layer
  uv (`ReRbrBumpUv`, `ReRbrBumpScale` the layer's relative repeat).
  Measured (release, 8 cores, shared machine; `Textures.zip` MB before -> after, import s where measured alone): Turini 506 -> 422, Sweden 542 -> 381 (58 -> 27 s), Greece 554 -> 382, Finland 757 -> 565, Wales 660 -> 557,
  Germany 590 -> 452. Turini 6 km scene pass 2.84 -> 1.91 ms, 2099 -> 1267 draws (1280x720, `--enhance all,grass`); first frame 5.9 -> 5.0 s. Turini's wall at 6 and 8 km is continuous (no blocks, seams or flat sheets), the 1 km barcode bands
  stay gone, Sweden's banks have no facets, Finland's grass grows. All 37 reference shots (`scripts/render-shots.py`, AC BTB stages among them) RMSE 0 against the build before. Sheets: `/tmp/luv/sheet-*.png`.
  Hafren's roads (G the skid layer, 0.1 to 0.5 over the road) went near white with a linear sum `1 - R - G - B, R, G, B` (it passes 1 where R + G does); the chain keeps the sum at 1 and they read as before.
  The white dashes on Hafren's road at 4 km (a grey paved stretch by road signs) in the earlier mask-bake render are in no layer texture, the atlas or any weight order (layer 1 alone shows none). `TBlendMap2/3` are greyscale height maps of their layer (pebbles, ruts, noise; Hafren 4 km: `set1_03_b`, `skd_01_b`), no markings; `BlendMaskUVScale` is 0 on every material read. Likely the old mask's rectangular cells over the set4 details' bright flecks (untested).
  Road blend (2026-11-24, `ReRbrLayerBlend`, `shade.rs`, `notes/btb.md`): `terrain_road` materials with `DetailBlendScale` and zero `Map2/3UVScaleAndOffset` offsets draw the DXBC's weights: `a = sat(1-R)`,
  `t = sat((h2-a)/(sat(a+S)-a))`, `R' = t²(3-2t)`, `G' = h3*G`, then the chain. h2 and h3 (`TBlendMap2/3`, red, resampled wrapped to the larger size, at the layer's own uv: same scale as the layer) ride in the alpha of
  layer 2's and layer 3's textures, re-encoded BC7 per (layer, map) pair (the layers' own alpha, the specular, is unread by the renderer). Every road material has both maps (`default_black` is real: the skid weight is 0 there);
  other shaders (`wsm_edge_nm`, `edge_nm`) keep the plain weights (formula unread). Greece 3.5 km: the black tyre stripes in the bends are gone (rmse 11 against before, 22% of pixels over 8/255).
  Roads with a `Map2UVScaleAndOffset` offset (2026-12-12, `shade.rs`): Spain's rock-bank roads (`rk*_offset`, `Map2` offset 0.4 to 0.588 in u; none on DR1 Greece/Finland roads, 612 offset terrain materials over DR1's areas, Panzerplatte and Lydden among them) now blend too: a layer's offset the mesh's uv does not carry (the first layer's it does, via `material::uv_transform`) is rolled wrapped into that layer's texture, blend alpha included, and the normal likewise (`texture::shift_wrap`). Spain 01 renders change only at those banks (rmse 9 at 4.6 km, 0 elsewhere).
  Finland, Hafren and Germany change by ruts and pebble-scale borders only (rmse 2 to 8); the roads still read grey and smooth next to DR's light dusty ones, which this blend does not explain (layer textures and the colour-map and
  lightmap diffuse are the same before and after).
  The other shaders take the chain mix of the weights, which is what the data gives there. Vertex colours are used as bytes over 255 (no gamma): snow, rock and road transitions read right. Greece's verges differ from the mask's (a grass layer on banks, less at some road edges): the weights are per pixel
  now; against the game itself unverified.
- (History, superseded by the above) the mask path:
- Drawn by ReRBR's `ReRbrLayer*` (no renderer change): per section a diffuse (colour map over its covered texels' mean, 30% of its hue kept,
  times the lightmap over its bright texels' mean, 80% strength), written as BC7 (DXT1 turned the smooth, nearly grey diffuse into
  the magenta and green blotches on Greece's roads: 5:6:5 endpoints per 4x4 block), and a 2048
  mask of the vertex weights rasterised in the atlas, both transposed; uv0 is that atlas; each layer's own texture is a detail at
  `uv0 * scale`, per island of the mesh (triangles joined by a vertex) at the repeat that gives the layer its metres (atlas rate per metre
  over the layer's), classed within 20% as a material of its own. Roads' ruts run along the atlas's u, hence the transpose.
  Islands whose layer runs at no one angle to the atlas, or whose atlas shears over 1.6, read the details at the world's (x, z) instead.
  Triangles whose atlas jump is 8 times the mesh's median rate (they join islands) keep the old single-texture draw.
- `TBlendMap2/3` (a height map the game roughens a weight's border with): used for roads since `ReRbrLayerBlend` (above); not by the mask path. Colour-map hue and
  lightmap strength are chosen by eye against the Steam store shots: Greece's section means run pink to blue, `ColourMapScale` is 2 on
  every material (so the game's neutral is a mid blue-grey, not grey). The renderer multiplies the textures as display values, so no
  gamma applies to our diffuse.
- Banks (Sweden's snow, Turini's rock, 2026-11-24): the torn triangle patches and colour stripes were not in the colour map or the lightmap (sampled at the second
  `ST` stream they are smooth: a render of colour times lightmap at the stream over the same view has none; the first stream's `zw` is the second layer's
  coordinates, 0 to 96 over a road mesh, not a map's; no material constant maps world or `zw` into the maps; vertex-shared uv2 is continuous, 0.3% of
  positions hold two uv2). They are the renderer's terrain detail: on faces steeper than about 30 degrees (`terrain_steep`, 0.6 to 0.85 of the face's up
  share) it replaces the layered colour by the draw's first texture (`terrain_even`, `terrain_bank`), which was the first layer alone (no macro colour,
  no lightmap), so each triangle's flatness switched it between the two looks (facets; with `--no-relight` and without `--enhance` the same). Proof on
  Sweden: setting the bank materials' magic to 0.3 blackened exactly the patch triangles and left the bank's body unchanged; flat diffuse or flat colour
  map showed it was the first texture on the body and the layered one on the patches. Fixed in `shade.rs`/`stage.rs`: the first texture of a material
  whose triangles are at least 3% steep (face up share under 0.85) is `Layers::bake`, the atlas's diffuse times the layers' mean colours by the mask
  (BC7, section-wide channel means); flat ground keeps its first layer (the grass reads it: a bake on Finland's verges lost the grass). Sweden `Textures.zip`
  439 -> 472 MB, import 39 s before and after; Turini's green, pink and yellow stripes are gone (grey rock), Greece and Finland unchanged apart from richer rock.
- Turini's rock wall at 6 km (`rck6-leaf` `terrain_rockbank.fx`, `rck6-snow`/`leaf-snow` `terrain_road.fx`; 2026-11-24), the blocks with seams and pulled streaks: not the bake, the world
  projection or the repeat classes alone (bake off, steep islands never world: same picture; classes at 0.1 instead of 0.4: fewer seams, same sheets). The wall is the
  layered draw (diffuse x mask x details) with the details at the per-island atlas repeat; the same wall drawn with its first layer at the mesh's own uv
  (`DBG`-skipped shading) is continuous, so the blocks are the islands' separate repeats and the flat grey-white sheets with straight edges are the snow layer's vertex weights
  (inf_05 is a flat white texture) without the game's height roughening (`TBlendMap2/3`, `DetailBlendPower` 4, `DetailBlendScale` 0.6, compiled shader: the formula is unread).
  The game's own layer uv is stretched on the overhangs too (the raw-uv draw shows the same smear). Steep rock islands: atlas to layer scale off by over 1.6 on 7% of the area
  (per-triangle repeats: 2%, but every triangle a seam: worse, tried). Found and fixed on the way: `Map<N>UVScaleAndOffset` of the second and later layers was ignored
  (mesh uv carries layer 1's only): Map2 is 2 on 109 Turini materials (snow, leaf), `[1, 2]` on 44; the layers' scales are now repeat times the layer's over the first's.
- Germany's road at 0.3 km (2026-11-24) is light concrete, not a converter defect: sections 5 to 8 and 14 are `Concblock` (`terrain_road`, layers `ger_pan_ral_set4_01_d` twice and a skid), and
  `set4_01_d` is the brightest road texture of the area (mean 145/139/130; `Tarmac_main` `set1_01_d` 126/124/122, `Cobbles` `set2_01_d` 136/132/123). In the shots the sunlit tarmac at 2 km reads
  about 150 (texture 126, renderer gain 1.2) and the concrete at 0.3 km about 171 (145 x 1.2): the same gain. Nothing wrong in the colour map, lightmap or mask (diffuse means 128 on every section).
- Greece route_0: import 8.6 to 25 s, `Textures.zip` 99 to 291 MB, with the BC7 diffuse about 45 s and 385 MB (plain RGBA: 458 MB); Finland route_0: 21 to 53 s, 109 to 349 MB. Seen at 0.1, 1.5 and 4 km: roads
  carry their ruts and Finland's grass verges, crisp detail at any distance; Greece's far hills (the mountain atlas, flattened in big
  islands) show streaks and blotches of the second layer.
- Vista (`vista.rs`), 2026-11-24: the far hills and valley (`NONLOD`, `terrain_track_vista_d4.fx`) were drawn with `TlargeColourMap` alone, a
  grey-blue macro tint (means 112/110/99), hence the pale blue-grey valley. The shader blends the earth, bush and rock layers (`TDiffuseSpecMap1..3`,
  means 145/124/97, 98/95/69, 114/109/90) by `TlargeBlendMap` (1024, same uv as the colour map; red the first layer, blue the second, green the
  third: the first mapping tried, blue first, gave olive green, this one the tan of the reference, chosen by eye) times the colour map times 2.
  Now baked per vista material at the colour map's size (layer means, BC7): Greece's valley is tan with olive scrub as in `greece-cockpit`. Import 31 -> 32 s,
  `Textures.zip` 403 -> 426 MB.
- Rock walls, Greece: not picked by slope; the game assigns materials per mesh (`terrain_rockbank` `fea_0N` layers, `terrain_rock_d4` `rck_a_d`/`rck_b_d` on
  `rck_c_d`'s atlas). Their layer uv is already metric (steep triangles, median 4.4 to 8 m per unit, 0.5 to 2 cm per texel), and `rck_a_d` is near
  neutral (102/97/93), `fea_06_d` 124/112/100. The blue-grey is the renderer's lighting: the same stage shot with `--no-relight` is warm and crisp (walls and valley),
  `--fog off` and `--sun midday` change little. Dropping the colour-map hue (`TINT` 0) or the lightmap's shadow hue did not change the walls. Not a converter defect.

- Turini's barcode bands on the road at 1 km (2026-11-24): `monte_a` (`terrain_road`) quads whose second-`ST` corners lie on one line of the lightmap (u constant, 192 triangles in
  `monte_a!3`, atlas area zero; found by skipping materials in the draw until the bands went, then dumping the triangles' `uv`/`uv2`). The details lie at `atlas * repeat`, so a degenerate atlas
  triangle drew one line of each detail across the road (dense stripes along it). `shade::collapsed` (atlas area per square metre under 2% of the mesh's median) keeps them in the shaded draw
  with the details read at the world and the layer's own repeat (`layer_world`): the atlas's maps along that line are smooth, as in the game. Drawing them unshaded instead (first layer alone) left
  light strips. Sweden 0.3 km differs slightly in its ruts (mean 3/255), Finland and Greece unchanged.
- Turini's near-black rock face at 3 km is not a converter defect: the section's diffuse at those triangles is 150/255 (x2 magic, layers `rck_06_d` mean 107, bright and detailed texture), normals
  agree with the faces, and with the bake off it is as dark. The same stage shot at 09:00 or 17:00 lights the wall fully (`--clock`): at 13:00 the wall faces away from the renderer's sun (azimuth not the
  game's, see "Sun and place"), so it is in shadow with little ambient. Fix belongs with the sun direction from `lighting_day.xml` (open) or the renderer's ambient on steep faces.

## Decals and birch trunks (Finland route_0), 2026-11-24

- The pale strips on the gravel are the terrain's `DECAL` tier: 73 materials, all `decal_ao_vc.fx` (`TDiffuseAlphaMap` `fin_ral_decal_01..04_d` DXT5, AO map, no
  `ST` second stream), `set*_mud` (tyre strips, ruts) and `set*_splats` (gravel patches). The shader's alpha is the texture's times the vertex `Color` alpha:
  mud's runs 0 to 255, mean 0.33, splats' mean 0.95 (histograms over all decal vertices). Drawn with the texture's alpha alone the strips were 3 times too
  opaque and flat grey. `import::decal_levels` now splits each decal mesh by its triangles' mean vertex alpha (4 levels, clear ones dropped), each level its
  own copy of the texture with the alpha scaled (`faded`). Shots `/tmp/dr-decals/after/shots/000.300.png`: the strips are faint tyre lines. The AO map and vertex
  RGB (mean 0.9 to 0.95, grey) are not applied.
- Birch trunks (`large_tree_tr`, `foliage_trunk.fx`, `fin_birch_full_01_tr_d`, 512x1024 DXT1, opaque, real, not a placeholder): the converter draws the right
  texture. It is pale grey (mean 166, 161, 153) with dark lichen and bark lines, vertex `Color` a grey AO (mean 0.9). So the bright white of the game's shots
  is its exposure and lighting (a sunlit trunk of 0.63 albedo), not the converter's pick: the trunks in shade read grey and dark. Nothing in the material (one
  texture, no tint constant: only `ScaleX_solo`, `ScaleY_solo`) to correct; left as is.

## Sponsor boards, 2026-11-24

- Boards, cloth and flags (`board.tga`, `cloth.tga`, `teardrop.tga`) name `sponsor_pack_<a-e>.pssg|sponsor_fallback.pssg#<name>` (Höljes has `e`). The packs are filled by the game at run time and are not on disk;
  `tracks/sponsors/sponsor_fallback.pssg` is a debug texture (flat green with "FALLBACK"), and the library only looked in the route and area folders, so the grey rectangle on Col de Turini
  route_0 (km 0.3, `route_objects.pssg` `Material #1`, `Object_Dynamic.fx`) had no texture at all. `texture::Library` now also reads `tracks/sponsors` and takes a pack's letter to one of the
  installed `sponsor_*.pssg` (91 files, each with real `board`, `cloth`, `flag`, `teardrop`, `arch`, `drape`), a quarter of the sorted list apart and wrapping: a real board (alpinestars) instead of grey or the fallback.
  The game's own pick per pack is unknown; the tint files (`sponsor_*_tint.xml`) are not applied. Other stages' shots at 0.3, 2, 4 km are unchanged (mean difference 0).

## DiRT Rally 2.0 textures, shading and light (2026-12-10; stage files `tracksplit.pssg`, `routesplit.pssg` as in 1)

- Texture formats of the stage files (Greece, New Zealand): `dxt1`, `dxt5`, `BC7` and the `_srgb` forms of each (same blocks), `u8`, `u8x4_srgb`, `ui8x4` (a spot-light cookie in `light_textures.pssg`, one cube-start map). `texture.rs` takes the first three; BC7 is passed through as a DX10 `.dds` (the renderer reads BC7; decoding and re-encoding would cost quality). A texture array (`arraySize` 17) reads its first slice only.
- Greece route_0: every texture its drawn materials name resolves (`tracksplit.pssg` holds them all; env test with `RBR_DIRT_RALLY_2`). 25 `*_lm.tga` in `tracksplit.pssg` are flat mid-grey stand-ins (512/1024, all identical), not baked light; `light_textures.pssg` is spot cookies and no other file holds a lightmap: DiRT Rally 2.0 lights dynamically. `shade.rs` treats a flat lightmap as none (kept it as a 0.6 multiplier first: dark patches on every section). Where the real ambient/sky data lives (`ambientLightMapXScale` in the lighting files) is not readable.
- Terrain shaders: `terrain_road`, `_rockbank`, `_wsm_blend_nm`, `_wsm_edge_nm`, `_infield_nm`, `_lod`, `_track_vista_d4` keep DiRT Rally's input names (layers `TDiffuseSpecMap1..3`, `TBlendMap2/3`, `TNormalMap1..3`, `TColourMap`, `TAmbientOcclusion`, `Map<N>UVScaleAndOffset`, `DetailBlendScale`) plus `TWetMask`, `PhongColour`; `ColourMapScale` and `TrackAOScale` are gone (`shade.rs` never read them: it fixes the colour map's multiplier at 2). `terrain_rock_d4` is gone. Greece draws with the 1 pipeline unchanged.
- Skid placeholder (2026-12-12, `texture.rs`): some areas' `tracksplit.pssg` carries a green wireframe car on black under a skid diffuse's name (`skd_02_d` Spain 02, USA 02; `skd_01_d` New Zealand, Argentina, Poland, `skid_metric` Poland 02; 4.04 % pure-green texels, mean 38/50/38, in every case) where the road/wsm shaders read it as `TDiffuseSpecMap3`: Spain 02 showed the cars as green rectangles along the road from 1.9 km on. The real skid textures (grey/brown streaks, the same image for `skd_01_d`/`skd_02_d` within a file) are in the area's `skids1/2/3.pssg` (the `surface_deg.xml` degradation levels; nothing else is in them), which the library never searched. It now searches them after `tracksplit.pssg` and takes a skid diffuse from there when the copy found is the placeholder (`Texture::is_wireframe_car`); sensible tracksplit copies still win. Spain 02 and USA 02 re-import clean; DR1 areas have no `skids*.pssg`, so 1 is unchanged there.
- Normal maps: DR2's are plain RGB in BC7, green down the image (the DR1 DXT5nm has green up): 45 of 49 Greece pairs integrate to heights that correlate best with their diffuse with green down; `Texture::normal_dds` tells the DXT5nm (vista maps, red 1 blue 0) by its channel means.
- `terrain_array.fx` (New Zealand, Poland and the other newer areas; no routesplit): one 2D array `TDiffuse`/`TNormal` (17 slices of 2048) over `TColourMap` (the section's colour picture, on `ST0.xy`). Vertex data (52 bytes): `Color` R,G,B = 8*slice+3 (slice = byte>>3), one triple per triangle; `ST0.zw` the tile uv (about 8 m per unit, `MESH_UV_METRES`); `ST1.zw` binary flags per corner choosing which of the triangle's slices the corner is: (1,*) first, (0,1) second, (0,0) third, so weights `[z,(1-z)w,(1-z)(1-w)]` and the rasteriser's interpolation blends them. `shade::split_array` groups triangles into a synthetic material per set of up to four slices (`shade::regroup`, below) (`name\u{1e}0.1.2`, layers `TDiffuseSpecMap<n>` with texture refs `name@slice`, resolved by `Library`) and writes the weights as the vertex colour of DR1's ReRbrLayer path; `WorldUVScale<n>`/`DifUV` give each layer's repeat. Colour maps keep their hue fully for array areas. The dark mass on NZ was the untextured earth cuttings (materials without a diffuse;). Vista masks of array areas are black where the first layer shows (`vista.rs` tells by >20 % of texels with sum under 20). Pale and dark hard-edged polygons on grass came from the grouping by each triangle's own slice set: every vertex is one slice (flags binary) and at shared positions the slices agree (a handful of 38 000 differ), so the data is continuous across edges, but neighbours with different sets drew with different materials (own detail mix and normal map). `regroup` grows regions of edge-sharing triangles (by position, 1 mm) up to four slices a material, a corner weighing each slice of the region's set (zero for the others): of the edges joining different sets 99.9 % have a union within four (NZ 01 route_0, biggest mesh: 24 217 such edges, 4 needing five slices, none six), materials of NZ 01 2718 to 2480, Poland 01 3106 to 2680, and the patchwork is gone from grass and road in the shots.
- Lighting (`lighting.rs`): `lighting_midday_dry_00.xml` (plain XML, `<param name="v" />`) stands for the day; `sunColour` is the sun's tint. The 1 rules for hazy and overcast rows read other units in 2 (`fogHazeBrightness2` 1000 to 6000, `fogHazeDistance` 5000 everywhere, no `HDRRange`) so 2 leaves the renderer's clear row; rain stands for the bad weather where a `wet` or `rain` file exists. The day's post effect is `<location>_<area>_midday_dry_00` in `game_1.dat`'s `postprocess/effects.xml`: no `ToneMap` `targetLuminance` nor `ColourBalance` `colour`; its `ColourBalance.saturation` (0.75 Greece/Wales, 0.8 Spain/Finland/Australia/Sweden, 0.85 New Zealand/USA; brightness 0.1 to 0.2 and gamma about 2 beside it, `ExposureCompensation` 0 to 0.2) is scaled by 1.6 into `saturation` (1.2 to 1.36: DR2_SATURATION in `lighting.rs`), since the 0.75 to 0.85 in its HDR chain behind its tonemap is not the same quantity as ours on the display-coded frame behind the renderer's photo curve and meter; its `Palette` (weight 1.0 everywhere; 40 of 42 areas `jhs_usa_2_palette`, Sweden `jhs_sweden_palette`) is the grade, read as for 1 (`grade::Grade::day`). `jhs_usa_2_palette` pulls dark tones purple (grey 26 -> 31/19/59, a brown shadow 51/38/26 -> 54/34/55; grey 0.6 stays near neutral 178/181/182): the violet shade on Australia and Spain is the table's. Since 2026-12-11 the importer kept half of a DiRT Rally 2.0 palette (`grade::DR2_WEIGHT`) so our light colours the shade; measured on Spain 01 (1, 3, 6 km, `/tmp/dr2-look`): the palette whole gave the widest luma range (169 -> 182 at 3 km) but mauve roads under our blue ambient, half kept the cast but flat tone, so now the tone curve is kept whole and the colour shifts half (`grade::DR2_TONE`/`DR2_CHROMA`, each node moved by the palette's luminance shift and that of its chroma): range 181 at 3 km, sat 0.162 -> 0.196 with the saturation, colourfulness 17.8 -> 20.7 (6 km: 40.4 -> 48.9); Greece 01 and New Zealand 01 reimported and shot alike (sat up about a sixth, range up a little), Australia/Wales/Finland/USA/Sweden with `saturation` only at their scaled values (1.2 to 1.36, colourfulness up about a quarter, Australia's red dirt and USA's autumn included, nothing garish); 1's palettes stay whole (matched against its frames). Ruled out on Spain: `sky_tint` 0/1 (1 washes the road blue-grey, 0 and 0.2 alike), colour-map hue kept whole (the maps are near-neutral; the shots unchanged), `sun_tint` scaled (the meter takes it back), no grade (warmer but the flattest tone). The flatness that remains on open neutral roads (Greece 01 at 1 km: luma range 84) is the renderer's sun-to-ambient ratio and its sky ambient flooding tree shadow, which no settings key reaches; a `[ReRbrAir]` ambient-strength key is the renderer's to add.
Routes: every area has six; route_0 and route_1 are its long stage both ways (same length), 2 to 5 shorter parts both ways. Long stages 7.7 (Argentina 02) to 16.6 km (Poland 01); the UK has four areas (Scotland 03/04, Wales 01/02), Twin Peaks route_0 only (3.6 km; 1 and 2 have no `progress_track.xml`). Skies: `tracks/generic/skies/<skyName>.pssg` in `game.nefs` (17 MB each, named by `skyName`), not read: the renderer's own sky is used, as for 1.

## Sun and place, 2026-11-24

- Light: each area's `lighting_day.xml` (binary XML, `param` elements) carries `rotationangle` and `heightangle` (Greece 01 30/45, 02 61/44, `day_alt` -91/15; Finland -90/45; Sweden -90/40; Wales 01 -161/48,
  02 43/48; Germany -134/35; Turini -105/31-34), the sun colour (`specular_colour`, Greece 1.0/0.93/0.84) and fog. The converter still writes AC's constant `sunDirection` (30 degrees up): the
  azimuth convention could not be verified. Tried, on Greece 01/02, Finland 01, Wales 02, Germany 01 and Turini: the day lightmap (`terrain_lm_day`, texel at each terrain triangle's `uv2`) against
  `max(0, n.s)` and a heightfield shadow march over the azimuth scan, then day-night, day_alt-night and day-day_alt per texel against the xml suns over rotation sign and offset: r 0.05-0.3, broad
  humps, the peaks disagree between day, day_alt and areas (Greece 02 340 against xml 61; day-alt 270 or 60 by sign). The lightmaps are ambient occlusion, not the sun. `sky_day.pssg` holds no sun disc.
  Open: decode `shadow_map_day.clm`, or a DR shot with known camera and sun.
- Place: `track.ini` carries `latitude` and `longitude` where the renderer's `countrycode` default is far off (Turini, Baumholder, Pikes Peak, Hell, Holjes, Lydden Hill: `route::place`).

## Hafren and Pikes Peak survey, 2026-11-24

- Pikes Peak route_0 imports (`import` allows area `pikes_peak`; `is_rally` stays for naming): 19.5 km, tarmac, 7.7 M drawn triangles; Hafren route_0 3.1 M. Shots at 0.3, 1, 2, 3, 4, 5, 6, 8 km, everything on.
  All 5200 (Hafren) and 15295 (Pikes) material texture references resolve to real textures (no placeholders, no missing); the black road signs at Pikes 4 to 8 km are the signs'
  backs (`Object.fx`, real `pke_rd_sign_*` textures), not a missing texture.
- Hafren's light towers (`core_event_lights_a_night`, 3 solids: `Object_Emis`, a shader with no diffuse `volumetrics.fx` of 448 triangles): the volumetrics are the light cones, additive in the game and
  untextured, so they drew as a dark blob wider than the road over the trailer (6 and 8 km). `mesh::types` now leaves `volumetrics*` out with the billboards.
- `Object_Cov` and `Object_2SidedCov` are cut-outs, not opaque (DXT5 alpha is the wire mesh of `wal_wirefnc_mid_a_1_d` and `pke_fence_02_d`, the branches of `wal_gateway_c_2_d`, the cable): `blended` took only
  `*blend*` shaders, so fences drew as solid slabs. `blended` now includes `cov.fx`.
- Road line on the collision (2026-12-11, `import::onto_ground`): DiRT Rally 2.0's AI road lies off `track.jpk` in places: USA 02 route_0 4.5 m above along all of it (85 % of the points failed the 3 m test), France 02 route_0 on 18 %. The line's heights now walk the collision from its first point (nearest ground within the road's grade of the last point, over a gap the line's own rise). USA 02 0/5151 points without ground, USA 01 unchanged (0/4925). France 02's misses (528/4452 after the walk) were the AI road running beside the road, not missing collision: 1 to 13 m aside through its wide hairpins (road widths 15 to 27 m there) and 4 to 8 m off a 6 m road from 10.1 to 10.6 km, over the slope below it (the VCQT box equals the header's in every cell; no cell over 600 vertices). Its 1018 progress gates (every 11 m) all cross on the ground, so a point without ground moves onto the gates' line (within 16 m), and the start, finish and splits are measured on the line after: France 02 3/4390 points without ground, tarmac; USA 02 unchanged (0/5151).
- Tree models by density (2026-12-11, `import::tree_reach`, `TREE_BUDGET`): a forest's frame was GPU-bound on tree triangles (USA 01 route_0 chase in the forest, 1080p ultra: 9.7 M triangles, scene pass 8.7 ms, 6.5 ms at 960x540). The trees with a billboard within 200 m of the road give each 250 m stretch a density (mean with its neighbours); a stretch's models swap to billboards at the `PROP_RANGES` step whose view holds 3 M of their triangles, 150 m to the 500 m of before. Route means: USA 01 22.3 triangles a square metre, Poland 01 15.2, Australia 01 9.1, Greece 01 4.3; stretches at 150/225/340/500 m: USA 01 0/43/8/0, Poland 01 5/19/28/16, Australia 01 0/12/16/27, Greece 01 0/0/0/40 (unchanged). USA 01 same view: 5.4 M triangles, scene pass 5.7 ms, frame 8.6 to 7.2 ms; the trees past 340 m read a little more orange as billboards (start and forest fly-bys), the farm section is the same.
- Vista black holes (2026-12-12, `vista::diffuse`): a blend texel whose channels sum under 20 baked to ground 0 in
  the non-array reading (weights normalised by their sum, which is 0), so Spain's `vista_inner` (46 to 59 % of its
  vertices on black texels of `spn_ral_master_vista_mk`, black only 3 % overall) drew a black band across the
  hillside at 2.5 km (pixel (17,17,42) against (110,99,92) after). Black there is the first layer, as the array
  reading already had it; DR1 Greece's vista maps hold no black texel and Finland's take the array reading, both
  unchanged. The bake's mips spread the black with distance.
- Wide ground tiles and farther swaps, DR2 only (2026-12-12, `import::FAR_CELL`, `NEAR_GROUND2`, `PROP_COST2`,
  `TREE_BUDGET`): a road view's draws were mostly 128 m ground cells (Spain 01 at 2.5 km: 5505 draws, the vista
  alone 400 to 800, Poland 01's detailed ground 9999 tile objects); DR2's opaque terrain (detailed, `LOW`, vista)
  is written in 512 m tiles, one draw a tile (the renderer's solo threshold), decals at the cell. Draws: Spain
  2500 m 5505 -> 3242, Poland 300 m 5126 -> 3098, USA 300 m 4478 -> 3546, at +0 to +7 % drawn triangles. The frame
  the tiles bought back pushes the detailed/`LOW` hand-over to 2.5 km (3.75 km as drawn), `PROP_COST` to 90000 and
  the tree budget to 4.5 M with a 225 m floor (USA's densest stretches swap at 340 m, 510 m as drawn, instead of
  225 m; its forest view holds 6.76 M triangles against 4.46 M). A far billboard read about 1.6x its model's
  luminance at the swap (up-tilted normal, denser atlas crown; the atlas and leaf albedos match), so DR2 billboard
  materials carry `ReRbrLight=0.62,0.62` and the pale silhouette flash is gone at the same ranges. DR1 keeps
  `NEAR_GROUND`, `PROP_COST`, the tree budget and the cell, and no billboard factor (its billboards read darker
  than its models, Turini). Frame times at 1080p under a load of 20 to 50 moved by less than the noise (drawn-only
  medians of 2, ±30 %); the draw and triangle counts above are the deterministic half.
- Far ground (2026-12-11, `import::terrain`, `NEAR_GROUND`, `DECAL_REACH`): a frame's draws on the converted stages were mostly ground past 3 km (Poland 01 route_1 from the road, 1080p ultra: 9373 draws, 7276 of meshes over 3 km away, LODOut 10000; Finland 01 4572 of 6445; AC Gabiria 1408 in all), each 128 m cell drawing each of its materials (Poland's array terrain splits into 2544), and the CPU's command encoding was the frame (12.5 to 13.7 ms, `finish scene commands` 7 ms). Each terrain file's `LOW` tier (`terrain_lod.fx`, one baked colour picture `TDiffuseAlphaMap` and lightmap a section, 16 to 28 materials, 60 k to 220 k triangles over the detailed tiers' area; Greece keeps it in `routesplit.pssg`) is now drawn from 2 km out (LODIn) and the detailed ground of a file that has one up to 2 km (the renderer reaches 1.5 times both), decals to 500 m; the vista stays whole. Poland 7.6 to 9.2 ms, NZ 02 route_0 4.0-7.2 to 3.9-4.6 ms; shots from the road along both show the same far hills, no seam.
- DiRT Rally 2.0 prop alpha (2026-12-10, `import::Placer::slot`): a DXT1 diffuse whose 1-bit alpha cuts out is transparent on any shader (Australia's branch cards `aus_decid_tree_01_a_br` drew as dark quads, Spain's `core_barr_fence_high_c` on `Object_Norm`), as are `Object_2Sided_NormAlpha` and `*_alpha_*` diffuse names on `object.fx` (Spain's balustrades); a pickup's DXT5 windows on `object.fx` stay opaque. Argentina's flat brown ground in the high preview is the vista (`terrain_track_vista_d4_array`, baked from its layers' mean colours); it sits level with the near terrain at their edges (median 0 m), and reads right from the road.
- Shade read blue and violet (Wales, Pikes Peak, Turini): the bakes carry DiRT Rally's own ambient and the renderer's clear-sky ambient came on top. `settings.ini` writes `sky_tint=0.2` (`[ReRbrAir]`, `notes/renderer.md`): 0 left Wales' roads warm brown, 0.3 and 0.5 left Pikes' asphalt blue, 0.2 reads near neutral on all five routes.

## Rallycross circuits, 2026-11-24

- Venues `sweden/holjes_rallycross` (routes 0 to 2), `norway/hell_rallycross` (0, 1), `uk/lydden_hill_rallycross` (0 to 2) import as ReRBR circuits (`circuit=1`, a closed driveline ring), through the same stage writer
  as the rally stages (`stage::Input::circuit`; the AC converter's circuit conventions: last ring point repeats the first, start, finish and end keys at `rbr_btb::circuit::FAR`, no pacenotes). The route files are
  the same set as a rally route's. `progress_track.xml` says `track type=circuit total_distance=<lap>`; routes are layouts of one venue (not directions): the
  lap is 1207, 937, 683 m (Höljes 0, 1, 2), 1036, 986 m (Hell), 1349, 990, 575 m (Lydden Hill); the gates run once round and the last lies one gate step from the first (8 to 15 m).
- Progress route id 0 is the lap: splits `finish` (the lap line; Lydden 0 and 1 name a late gate, the rest gate 0), `first_corner` and `time` ones (1 to 3). Route id 1 is the joker lap: `joker_lap_start`
  and `joker_lap_finish` gates and `jokerGates` (the detour's own 13 to 17 gates). The joker lap is not imported.
- `ai_track.xml` holds the gates of every layout of the venue (Höljes 182 to 219, with unlinked ones), `links` (`from_gate` to `to_gate`) and `fork_sets` (`decision_type=joker`: a fork's branch used for `race` is the
  lap, the `joker` one the detour; Hell has a second fork on the detour's own gates). The lap is the links walked from the gate nearest the lap line (among gates that have a link out), the race branch at each fork,
  until it returns (`route::lap_road`): its length is the file's `total_distance` within 3 % on all eight routes. Gates are 8 to 30 m apart (Höljes 2's 20 to 30 m), the line is cut at the 2.5 m
  resample like a rally route's.
- `grids.pssg` holds a standing grid (`grid_start_standing_*`, slot_000..004, rows `grid_start_staggered_*`), but its pole lies 20 to 34 m off the road and 3 to 5 m high on all three venues (the
  progress gates and the AI road agree on the road, the grid is not on the lap), and the grid's matrix has the track going -z (slots at +z are behind): not used. The car stands 3.7 m behind the lap line
  as on a rally route, and the lap is timed from 1 m behind that, the ring's seam: a car on the seam itself could come out with progress just behind it and the next step counted a lap (Lydden Hill 0: Lap at 0.15 s
  with the seam at the spawn, 109.6 s with it 1 m behind; Höljes 2 had been lucky). The AC converter's circuit has the car on the seam: the same risk there.
- Titles: `Höljes`, `Hell`, `Lydden Hill` for route 0, `<venue>, layout N` for the others. Physics by the majority rule: tarmac on all eight (Höljes and Hell are part gravel, which keeps its surface ids but
  drives on the tarmac tyre model). Rallycross has no codriver files: no pacenotes are written.
- Imports (release, 8 cores): 28 to 47 s; 442 k to 601 k drawn triangles (Hell 0 5.8 M instanced), 83 k to 380 k collision triangles; Hell 0 and Lydden Hill 2 reach 65.4 k of a cell's 65536 vertices.
- Driven headless (btb-autopilot, car 2, `--laps 1`, `rbr-standalone` Started, Sector x3, Lap, Finished): all eight lap and finish, 0.7 to 1.2 m off the driveline at most; lap times 135.9, 95.0, 71.5 s
  (Höljes 0 to 2), 95.2, 91.6 s (Hell), 109.7, 90.7, 53.8 s (Lydden Hill). Shots (everything on, 4 points a venue, route 0): no converter defect specific to rallycross seen; Höljes' and Hell's gravel
  loops draw as dirt under the tarmac tyre model.
- Not done: the joker lap (the detour and its `jokerGates`; a circuit has one line), the start grid's real place, the venue's own start (the grid is the heat start; the lap line is the finish line).

## Normal maps and gloss, 2026-11-24

- Encoding (every `TNormalMap*` of props, terrain and trees alike): DXT5nm, alpha is x, green y, red 1, blue 0. Green points up the image: integrating 44 terrain maps to heights (Poisson solve over the four
  sign choices), 35 correlate best with their diffuse (cracks and mortar low) with `dh/du = -x/z`, `dh/dv = +y/z` (v down the image), the other three choices 0 to 5 votes. `Texture::normal_dds` writes red x, green
  `255 - y` (along v, as the renderer's `bumped` reads it), opaque DXT1, as the AC conversions' normal maps are stored.
- Gloss: props carry a separate `TSpecularMap` RGB (rock 4 to 15 of 255, painted cars R about 90, G 120 to 216, B about 20; channel meaning unread, there is no spec constant in any material). Written as the red
  channel in grey (`specular_dds`), `SpecularColor` 0.5, `SpecularPower` 40, ReRBR's `BTB_DiffuseBumpSpecular`. At 1.0 and 16 painted car bodies read white in the sun.
- Props (`import::Placer::slot`): solid materials (not `blended`) with a `TNormalMap` and/or `TSpecularMap` write both; leaves and wire keep the card. The tree sheets' (`treesheet_foliage_norm`, billboards) normals are
  not used.
- Terrain (`shade::Layers::normal`): the ground's renderer path is `ReRbrLayer*` plus one `normalTexture` read at `uv0 * ReRbrBumpScale`, the same uv the details use, so no renderer change: a material
  takes the normal map of the layer that weighs most over its triangles (vertex weights), at that layer's repeat (`scale` of its mask channel). Not for the islands read in the world's (x, z): the bump has no
  world mode. One normal per pixel for all four layers (a per-pixel sum by the mask) would need the shader to sample four normal maps.
- Result (Turini, Greece, Sweden, Finland, Wales at 0.3, 2, 4 (6) km, `--enhance all`): RMSE against the diffuse-only conversion 1 to 6 of 255 (Turini's rock wall at 6 km 9): grain on rock, gravel and snow, car paint with a soft
  highlight, no sheen elsewhere. `Textures.zip` +30 % Greece 450 -> 554 MB, +33 % Turini 397 -> 506, +20 % Sweden 452 -> 542, +31 % Finland 577 -> 757, +22 % Wales 539 -> 660 (DXT1 normals, 5:6:5). Import under load
  (average 15 to 20): Greece 59 -> 65 s, Turini 51 -> 54 s. Viewer frame at Turini 6 km (1280x720, all on, `--frames 60`): 14.9 to 15.4 ms before, 13.7 to 14.4 after (noise; nothing measurable).

## Light, haze and weather (2026-11-24)

- What the game ships per area: `lighting_{day,day_alt,night[,night_alt]}.xml` (binary XML, one attribute per `param`; wet variants on Hafren, Turini, Finland, Germany, Sweden, none on Greece), `ambientmaps_*`,
  `envmap_*`, `skymap_*.clm`; per route `sky_*.pssg`, `route_skymap_*.clm`, `ambient_sh_*.bin`, `pfx_atmospheric.xml` (`weatherType` dry/wet times `lightingType` day, day_alt, night). `postprocess/effects.xml` has one effect per
  variant (`t~<location>~<area>~<variant>`: `ColourBalance.colour` (saturation: Greece day 0.75, Hafren day 0.71, Turini 1.0), `ToneMap` target 1.0 to 1.1 with a min/max luminance clamp, `Vignette`, bloom, `Palette`
  `dd_<area>_<variant>`); the palettes are 32x16x16 RGBA8 colour-grade LUTs in `palettes.pssg` (gzip PSSG, axes G, B, R; Greece day lifts blacks to (0,0,6) and cools mid-grey to 136/142/153). Not read: the LUTs, the skymaps, the
  sky meshes, the ambient SH. Which variant an event runs is not on disk (only thumbnail names `..._day_alt_dry.tga`).
- `lighting_day.xml` values (Greece 01 / Hafren 01 / Turini 01): sun `rotationangle`/`heightangle` 30/45, -161/48, -105/31; `specular_colour` (sun) 1/.93/.84, .90/.92/1, .90/.93/.93; `fogHazeDistance` 12000, 4000, 3000/6000;
  `fogHazeColour` (.51,.63,.74), grey .44, (.77,.88,.93); sun-side `fogHazeColour2` x `fogHazeBrightness2` (1,.95,.87)x1.37, white x1, (.59,.79,1)x1.3; `HDRRange` 2.2, 0.7, 2.2 (Hafren's day is already overcast); `vfogEnable` false
  everywhere; `skyGlobalColour` .69, .60, (.72,.80,.84).
- Importer, `lighting.rs`, from the area's `lighting_day.xml` and `t~..~day` post effect, written to `settings.ini` `[ReRbrAir]` (`notes/btb.md`). Since 2026-12-03 `aerosol` and `fog_color` are not written or read (the country's climate sets the clear air, `notes/renderer.md`); the haze's reach and brightness still pick the hazy good row. Before: `aerosol` = 1.2 / `fogHazeDistance` (km, the nearer of the two), clamped 0.05 to 0.2 (Greece 0.10,
  Hafren and Turini 0.2); `fog_color` = the haze's colour half-way to its sun-side one (each scaled to its brightest channel); `saturation` = `ColourBalance.colour`; `exposure` = `ToneMap.targetLuminance` (the min/max clamp only
  bounds DiRT Rally's own adaptation, which our meter does; Hafren's 0.315 to 0.555 pins it, not reproduced); `sun_tint` = `specular_colour` over its luminance.
- Calibration (Greece 9 km, Wales 3.5 km, Turini 3 km against `/tmp/dr-gp` frames): on a clear row the aerosol and haze hue are weak (aerosol 0.05 to 0.16 and a warm or grey hue move the far hills a few levels; saturation 0.75
  and the tint are subtle), the pale horizon and hills of the frames come from the row: hazy (`41M_hazy_clear`) for Greece and Turini, overcast for Wales. The converted stage's `aerosol` and hue apply only on clear rows
  (`skylight::sky_uniform`), not on hazy, overcast or rain.
- Brightness against the gameplay frames (2026-11-24, `sun_stops`): the converted Finland and Germany roads read 100 to 110 of 255 against DiRT Rally's 150 to 200 because the renderer exposes a sunlit clear day 1.5 stops down (`post::SUN_EXPOSURE`, a photo's look; scaled by the sun's share and the clouds'), while DiRT Rally's sunlit gravel is not held down; Greece (hazy) and Hafren (overcast) were already level with the frames since their share is small. Measured (Finland 12 km road/grass, Germany 9 km road, Greece 6 km, Hafren 3.5 km road): `sun_stops` 1.5 -> 0 gave 108/98/86 -> 160/145/128 (grass 80 -> 121), 116/112/103 -> 169/163/151, 104/92/82 -> 108/96/86, 125/124/123 -> 127/126/125 (DR frames: Finland 169/154/145 shade, 198/175/159 sun; Germany sun 152/133/105; its road is more orange, hue not addressed). Importer writes `sun_stops=0` always. Ruled out: `exposure` alone (1.8 -> x1.26, 3 -> road 171 but Greece and Hafren go pale grey, 184/178/166 on Germany), the diffuse bake (its section mean is 0.5 x `magic` 2: the layer's own albedo, `ColourMapScale` is already honoured), `HDRRange`, `gi_*` and `deferred*` fields (no pattern against the needed factors 1.8 Finland, 1.3 Germany, 1.0 Greece and Hafren).
- Colour grade (2026-11-24, `grade.rs`, `[ReRbrAir]` `grade`): the palette named by the day effect's `Palette` (`dd_<area>_day`, `palettes.pssg`, 32 x 16 x 16 `u8` BGRA, texel x = G, y = B*16 + R) is written as a 32 x 256 RGBA PNG in `Textures.zip`; the post pass applies it last. Input space: display-referred (sRGB-coded, after tone curve and saturation). Measured offline on Germany's frames (3 patches at the one aligned location, DR 5:24 against our 9 km: sunlit road, shaded road, sunlit grass): the LUT on the linear light is out (sunlit road 37/27/18 against DR 139/116/89, rms 56 against 33 ungraded); on the coded colour its hue lands on DR's (road R/B 1.60 against DR 1.56, ungraded 1.12). The gamma 0.9 before or after the table, pure 2.2 against sRGB, are not separable on these frames (rms 24 to 26 for all: our scenes and DR's differ in content): not modelled. Germany day's `tintAmount` is 0, so `tintColour` is unused; `gamma` 0.9, `colour` 0.95 (the existing `saturation`) and `hdrWhiteout` 1 are left out. Finland's day palette is the identity, Hafren's and Turini's close to it, Greece's lifts mid-grey 128 to 154 (luma) and warms. The table brightens, so the importer takes its lift at a sunlit road's grey (0.6) back out of `exposure` (`Grade::lift`, `Lighting::graded`: exposure divided by (luma out / in)^2.2). Renders (1280x720, default enhancements, road box bottom centre, before = no grade, after = grade and exposure divided by the lift): Germany 9 km 155/155/154 -> 168/152/128 with the compensation alone, DR 139/116/89 (sunlit gravel 152/133/105), so Germany's exposure is trimmed by 0.76 (`grade::trim`): 145/130/106, the road and grass turn orange and golden as in the frames; Finland 130/122/116 -> 129/120/114 (identity table); Hafren 138/136/133 -> 123/128/126 and Turini 141/130/117 -> 138/131/124 (near-identity tables); Greece 108/97/87 -> 125/95/88: level in brightness but the table, which cools and pinks mid-grey (128 -> 164/149/148), turns our grey-brown road pink where DR's golden road (194/169/144) is warm before the table: Greece's look wants a warmer pre-grade (sun and haze), not shown to match. `sun_stops` had no effect in the plain viewer then (the sunlit offset needed `--enhance lighting`, our lighting, the only look since 2026-12-03), so the retune is by `exposure`. Finland's road reads 130 here against 160 at the same settings in the earlier measurement (main moved since), DR 177/156/144.
- Own weather (`track.ini` `weather_good`, `weather_bad`, `Season::with_own`): `weather_good` = `41O_M_norain_lightcloud` when the day's `HDRRange` is under 1.5 (Hafren), else `41M_hazy_clear` when `fogHazeBrightness2` >= 1.3 or the
  haze reaches 6 km or less (Greece, Turini, Sweden), else none (Finland, Germany stay on the retail good row); `weather_bad` = `41O_M_lightrain_heavycloud` where the area has a wet variant. Wales' own good weather has no damp
  road (no map 41 row has a damp, heavy-cloud, fog-free section); `lightfog_heavycloud` was too thick against the frames. Open: the clock and the sun's azimuth (see "Sun and place").


## Grass, 2026-11-24

- `grass.grs` (per area; all 18 retail files read, `grass.rs` tests): `u32 7, T (8 types, Lydden Hill 6), N, 0`; words 4 to 908 the tuft types'
  parameters and names (`t<type>_<model>`, `type_0T`: not read); word 909 on N ascending byte offsets, the cells after. A cell: `u16 vertices, u16
  triangles`, 3 zero words, box `[xmin ymin zmin xmax ymax zmax]` in DiRT Rally's world, vertices of 8 bytes (`u16` x and `u16` z over the box, `u8` y over its
  height, 3 bytes `11 10 84` but for 7% of them: RGB565 grey 0x8410 with `ff` before it where it differs; a tint, not read), triangles of 4 bytes (three
  indices, a flag). Flag bits 4 and 5 are a class 0..3 (0 a 3 to 8 m band at the road's shoulders, 1 the main field, 2 and 3 other zones: Greece's south
  and Wales' tarmac sections and forest; their meaning is not known), bit 3 and the rest not read.
- It is the terrain surface where grass grows, the road cut out, 4 m triangles away from the road: vertex heights lie on the gates' crossings to 0.25 m (Greece, 839 gates, median
  0.03 m), vertices on an exact 4.00 m lattice, holes where nothing grows (4 m squares in Wales' verges). Greece 362 k vertices, 439 k triangles; Wales 718 k and 847 k; the area's
  routes share it. Grass lies within 8 m of at least 96 % of every rally route's gates (Pikes Peak 55 to 99 %: rock).
- `ground_cover.pssg`: one quad a tuft (`RENDERNODE t<type>_<model>`, 53 on Greece; position extents are its size in metres, `uv` its rectangle in `gc_billboard_d`, a
  2048 x 1024 DXT5 atlas: Greece's is dry golden grass, thistles and scrub, Wales' green grass, rushes and brambles). `ground_cover.xml`: draw distance 150 m, fade 120 + 40.
- Import (`grass.rs`, `stage.rs`): the triangles are rasterised to a 2 m cover map (class + 1, centres within 0.4 m of a triangle) over the drawn rectangle, as
  `Textures.zip`'s PNG with `cover=` and `cover_rect=` (`notes/btb.md`); the atlas goes in as it is, `grid` one texel a cell, `base=0`, one group holding every model with its
  rectangle and metre size as `SIZE_MULT` (`size` makes a cell 1 m: 3.2 clumps a m2, `Fx::density`), a model taller or wider than 0.8 m rarer by the square of the ratio. The
  terrain materials (not decals) carry `ReRbrGrass=1`; the map alone decides where. Every class takes the same pieces (the class is stored for later).
- Result (all enhancements, `--enhance all,grass`, 0.3, 2, 4 km, `/tmp/grs/cmp-*.png`): Greece's verges grow golden tufts and scrub where they were bare, Wales' green tufts line the road in the forest, Finland's tufts replace the old lawn, all in the atlas's own colours
  and sizes (first render: olive and 5 m bushes, from the base cards' ground hue and size spread; see `notes/btb.md`). Viewer load (1280x720, `--screenshot`, best of 2): Greece 6.7 s both, 1.78 to 1.84 GB;
  Wales 9.35 to 9.05 s, 2.67 to 2.68 GB. Greece `Textures.zip` +0.25 MB (400.22 to 400.48 MB); import time unmeasured (the machine was shared). The 37 reference shots: RMSE 0 against the build before.
- Open: the class's meaning (which tufts each zone grows), the types' parameters (counts, scales), the tint bytes, tufts' densities against the game's (ours is a guess from the reference shots).

- Cost (2026-11-24, RX 9060 XT, 3840x2160, Ultra, dense grass, autopilot): Finland's cover-map atlas has 4149 pieces and `piece_of` scanned them linearly in the grass compute (grass pass 9.8 ms; GPU frame 25.1 -> 15.1 ms with grass off); a binary search makes it 0.12 ms (17.5 ms frame incl. the grass draws), 37 shots and 6 DR shots RMSE 0. Turini's `scene` 10.4 ms: instanced draws 5.2 (alpha-tested foliage 3.9, opaque 1.0), baked opaque terrain 2.2; lighting off 5.6 (shadow sampling 4.8); grass draws 0.25; `RBR_BTB_INSTANCE=off` 15.9. Instanced groups beyond 250 m of their centre are most of the instanced cost (about 4 of 5 ms; machine shared, noisy): 3 to 4 k-triangle trees run to ~1 km before the billboard. Tree models now stop at 500 m (`TREE_REACH`, 750 m with the renderer's band), then the billboard: Turini GPU frame 16.5 -> 14.4 ms at 4K (scene 11.5 -> 8.5), the frames at 1, 3, 6 km and Finland's at 2, 8 km RMSE 0.8 to 1.5 against before (noise). Swaps at 340 or 510 m saved up to 4 ms but the billboards read darker than the models' needles there; drawing the billboards as instances (the models' light) did not change that.

## DiRT Rally 2.0: collision, surfaces and grass (2026-12-10)

- Collision cell (`collision.rs`): the header, the codes, the triangle record and the slots are DR1's; counts are positive; a `VCQT` v1 block sits at 96 (told by it) and the vertices start at 144, 16 bytes: `f32` x and z as fractions of the box, `f32` y absolute, pad. All 172 routes of the 40 areas decode, every gate (111,689) lies on collision within 0.5 m; greece_rally_01 route_0 has 760,321 triangles (DR1's ghymno: 710,212).
- Surface codes (`surface.rs` module doc has the table and each family's evidence): kind letters plus the area's digit (`GD2`, `TS0`), no wet codes. Resolved by `surface_materials.xml` (`game_1.dat`, BXML, 316 materials; `surface::Materials`): each code's `base_name` chain ends in a DR1 code (`GD0+ > GLD+ > GLD_ > PBSE`), and the DR1 table maps that; no code of any area's collision is unresolved but `SSS+` (`> SWL_`, loose-snow class: kept 117, packed snow). Changes from the earlier name-and-place guess: `GD2/0/3/5/8/9+` (the road of most areas, 7 areas for GD0; 2.4 M triangles over each area's route_0) 49 -> 17 (loose `GLD`, not hard `GHD`: Greece's GD2 lying on DR1's `GHD` was the local DR1 road, not the inheritance; `GD6/7` stay 17); `GGL+` (`> GSL+`, grass) 21 -> 113; `GLL/GLF/GLS+` (`> GLE+`) 17 -> 21; `GWS+` (`> GMW+`) 113 -> 21. Unchanged: `GH#` 49, `GM#`/`GV#` 21, `GB#`/`GT#` 1, `GR#`/`GS#` 113, `DB#`/`DL0` 141, `DR#` 133, `MB0/MD0` 149, `TS#` 37, `TR#` 69, `CO#`/`CN0` 65, `SN#`/`ST0`/`SC1` 9. All of these ids are in the loose class, so each area's `physics=` is unchanged; the road's grip id changes. `ROK+`/`RBK+` (14 areas, 3.7 M triangles over route_0s) inherit `TRM_` (the hard class) and stay rock 49. DR1 has its own `GD2`/`GM2` (`surface::rbr`, used when there is no materials file).
- Gravel ids by depth (2026-12-10, after "very grippy" on the DR2 stages): NGP gives all gravels nearly one grip (μs 0.865-0.900; NGP.dll via `rbr-tyre-lab --example materials`) and the looseness from the layer (`SoilThickness`: 17 and 21 9 mm, 49 15, 9 and 13 17.5, 41 22.5, 1 and 5 25, 33 30 mm; dirt 133 0.84, 9 mm). DR2's `surface_materials.xml` gives every gravel and dirt one tyre class (`GVLD`) and a `MECHANICS` `depth`: GLD 5 mm, GMD/GHD/GLE/GVO 8, DRT 10, MUD 12, SND 30. RSF's 94 BTB gravel stages drive mostly on 49; its 331 gravel `.mat` grids spread over 49, 17, 33, 13, 9, 41 and 133. Now GLD 13, GMD/GHD/GLE/GVO 41, DRT 5 (from 17, 21/49, 133), the gravel default 13, sand 33 (from 9: DR2's 30 mm); banks, rock, mud unchanged. Rock (`ROK`/`RBK`) stays gravel 49 though DR2 files it under tarmac (`TRM_`): rocky verges of a gravel stage would grip like a road. Not yet driven against an RSF stage.
- `grass.grs` v15 (and Twin Peaks's v9) read (`grass.rs` module doc): 20-byte vertices, shorter cell header, table length by its ascent. `ground_cover.pssg` reads unchanged on all 40 areas. The tufts' atlas is the billboard material's first texture input (`TDiffuseAlphaMap`): DR2's file also holds its normal and specular maps and a clutter material's atlas.

## Stage previews, 2026-11-25

- DR's own menu pictures are not in the install (frontend bundles hold HUD art, `game.bin` is encrypted), so the launcher card's picture is rendered by ReRBR's `viewer` from the stage (`preview.rs`): `viewer --camera --screenshot`, 1920x1080, 13:00, the stage's `weather_good` sky, everything on (`all,grass`), no HUD, no car. Written as `preview.png` and named in `track.ini` `splashscreen`, so `btb_picture` shows it with no launcher change (checked on `rerbr --screenshot`, Ghymno 1).
- Viewpoint rule (`preview::viewpoints`, from `driveline.ini` alone): the bends between 8 % and 92 % of the course ranked by plan-heading change over 40 m either side (first on a tie, none within 300 m along the course of a better one); an odd route (the reverse of its pair, `dr-conversion.json` `route`) starts at the second, so a pair differs; if more than 2 % of the picture's top third is under luma 40 (terrain missing past the edge, deep shade) or fewer than half of the road points (20 m either side of the apex, projected through the camera) show smooth road (luma spread over 9x9 px at most 16: the viewer has no depth output or switch to hide trees, so foliage is judged by its busy texture), the next bend is tried, up to 5, and the best kept. The eye on the road 60 m before the apex and 14 m above, looking at the apex. It picks hairpins on Ghymno, Turini and Hafren, junctions on Finland and Panzerplatte.
- Hooks: `rbr-dirt-rally import` renders it after the import (the `viewer` beside the program, `$RBR_DATA/Maps`; a failure is a warning, `--no-preview` skips it); `rbr-dirt-rally preview STAGE_FOLDER... [--viewer] [--maps]` makes or remakes it. The launcher makes it too ([Launcher import](#launcher-import-2026-11-27)). 26 installed `DR_*` folders done, 15 s each. A later `import --replace` without the viewer leaves the folder without it until `preview` is run.

## Launcher import, 2026-11-27

- Where (`game_page.rs`, shared with Assetto Corsa Rally): the Import page's "From games you own" cards and the top cards of Get more stages open one picker a game. The player chooses the game folder with the file dialog; nothing is searched for (user decision, 2026-11-27: `Install::find` is the CLI's only) and the folder is not remembered between runs. `Install::at` takes the game folder, its data folder or `tracks`; anything else says so and offers another folder.
- List (`listing::list`): the 72 rally routes and 6 Pikes Peak sections (routes 2 and 4 of each of the three areas), by location, each with `route::title` and its length (0.27 s for all). Rallycross is not offered yet (the import still converts it). Pikes Peak: route 0 is the full climb (19.5 km), 2, 4 and 6 its sections 1 to 3 (their gates lie on route 0's at 0 to 6.3, 6.3 to 12.8, 12.4 to 19.5 km). Route 0 and 6 are held back: 45 driveline points (112 m, 13.6 km up) have no road collision in `track.jpk` (the only surface under them is 4 m below, facing down), so route 6 fails the import's 1 % check and route 0 passes it (45 of 7829) but a car sinks 4 m there (autopilot, headless, finished the 19.5 km). Converted 2026-11-27, all 12: 59 to 96 s, 0.77 to 0.92 GB, sections 1 and 2 with no point missing. "Each stage's long route" ticks route_0 of every rally area. Stages already in `tracks/` show as Added and cannot be ticked. A stage is 0.4 to 0.9 GB (the footer says 0.6 GB each).
- Run (`content::games`, started by `Form::start_run`, the Add's own run): one stage after the other into `<player folder>/tracks`, the Add's progress line (`Progress::subject` names "2 of 5: Greece, Ghymno 1, long forward"), Cancel (stops the stage running, nothing left of it; the rest are reported as not added), toast and Last import with Open in Stages. A stage that fails or is already there does not stop the others.
- Picture: after each stage `preview::render` runs the `viewer` beside the launcher with the launcher's `child_env` (the game folders), about 15 s; no viewer, no picture (the card shows the driveline); a failure adds "(its picture couldn't be made)" to the line and the stage stays.
- Checked 2026-11-27: `a_real_route_adds_and_lists` (`RBR_DIRT_RALLY`, with `RBR_VIEWER` and `RBR_DATA` also the picture): Ghymno 1 first half converts through the Add in 37 s with its picture and lists as a DiRT Rally import; `the_real_install_lists_every_rally_and_rallycross_route`; `--screenshot` `import-dirt-picker.png` (fixed listing) and `get-more-stages.png`. Not checked: a Windows install's layout, and the folder dialog on Windows or macOS (the launcher's own `job::pick_folder`).

- Shaders of the stage files (survey of every rally area's `tracksplit`/`routesplit`, 2026-12-10): the DR1 terrain set (`road`, `rockbank`, `wsm_blend_nm`, `wsm_edge_nm`, `infield_nm`, `lod`, `track_vista_d4`) in Australia, Finland, France, Germany, Greece 01/02, Spain, Sweden, Wales, USA; `terrain_array` with `track_vista_d4_array` in New Zealand, Poland, Argentina, Scotland 03/04; `terrain_simple`/`terrain_simple_nm` (3 or 4 materials in France 01, Greece 02, Twin Peaks, Scotland 03: one layer, the DR1 input names) go through the layer path as they are; `decal_ao`/`decal_ao_vc` decals. Every terrain, decal and array material of route_0 of all 26 rally areas, the rallycross venues and Twin Peaks has a diffuse input or a layer plan (none bare).
- Through the archives (`Library::file` read the stage file's bytes before looking in its cache, one inflate of a multi-hundred-MB entry per texture): the Greece resolve test went from over 20 minutes to 16 s. Greece route_0 reaches the end of the props and trees from the archives in 79 s (release, 7 cores).
