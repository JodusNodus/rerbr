# Playground (rerbr)

[Shared roadside props](stage-props.md) covers the GLB catalogue and track-maker placement.

[Open the plan](playground.svg) directly in a browser to highlight a route. Concept 04E starts
on the southern tarmac straight facing west. Free roam has no compulsory route or finish trigger.
The Mixed Lap overlay shows the optional circuit and its direction.

Version 0.39 shades the washboard's packed troughs and loose limestone crests through the existing
gravel layers. The shading tapers across the lane and at both ends. All seven prepared stage files
match 0.38 byte for byte, including the collision and driveline.

Version 0.38 adds nine numbered areas, a map at the start, an entrance board, three directions
and two warnings. The full local build fits all 42 roadside models on one atlas page by reusing
identical sign textures. The boards are optional scenery and the collision file matches 0.37.

Version 0.37 narrows both braking lanes and their turnarounds from 12 to 8 m. Reflector posts sit halfway between
the 50 m markings and the braking boards keep their original distances.

Version 0.35 grades the grass scans with Spa’s shared winter palette and breaks up the sealant around repairs.

Version 0.34 uses the shared `rbr_btb_writer::roadside` field on a non-colliding strip inside
the asphalt perimeter. Both atlas halves share the same repairs. Deciduous cover outside the
edge selects the leafier half. Hedge cards use the same autumn treatment as Spa hedge faces.

Version 0.32 uses late November, the season of Spa’s `ortho::november` and `november_far`
in the track maker. Playground bakes its own colours into the stage. Oak, beech, birch,
alder and hornbeam lose groups of leaves at different rates. Conifers stay green and more
leaf litter shows under deciduous trees. The shared GLBs, weather and tyre selection stay unchanged.

The visual landscape extends another 1.6 km beyond the basin. One 15,960-triangle mesh
meets all 570 boundary vertices and uses a single 1024² map. From 0.36 the backdrop shows woodland
only in the terrain texture. Tree strips stop at the edge of the basin. The backdrop has no collision or
shadow casting. The prepared mixed course collision file matches 0.31 byte for byte.

From 0.22, `track.ini` sets `physics=gravel` for free roam and the test lanes. The launcher
uses the gravel car setup and matches Auto tyres to the weather. In good weather, `rerbr --command`
selects `--surface gravel` and `--tyre 3` on both Physical and NGP. Bad weather selects wet gravel
(5) on NGP. A fixed tyre still overrides Auto.
Each road retains its own contact material, including the tarmac starting straight.

In 0.21 the start faces west with two service canopies and a windsock to the right.
A single canopy overlooks the jumps. Banners mark the north gate and the loose pad exit.
These are static landmarks without collision or session triggers. The equipment stays at
least 2.5 m from the roads (`service::equipment_keeps_clear_of_road_edges`).

![Playground (rerbr) plan](playground.svg)

Inside the translated map group, 1.5 SVG units equal one metre east or south of the northwest corner.
The 667 × 433 m layout shares pavement between routes. Use one drill at a time.
Coordinates below refer to SVG units. The labelled axes and 50 m grid show real distances.
Main roads are nominally 7 m wide, suspension lanes and braking strips 8 m. Keep the braking strips and skidpads level.

- **Mixed lap.** Start at (875, 603). Turn right at the end of the straight, follow the western
  woodland road through the loose pad and turn north into West Bend. Cross onto gravel at
  (600, 110), sweep around the pit and take both hairpins at the Hook. At (600, 390) return to
  tarmac and turn right onto the south side of the drift loop. Follow the tyre marks west through the sealed pad.
  Head south across the drift line, take the three jumps eastbound and turn right twice
  to rejoin the starting straight. The washboard stays on its own branch.
- **Drift Loop.** A 449 m tarmac circuit runs around a grass infield. Link the broad east turn
  to the tighter west return on 10.7 m wide pavement. Stay left at the southwest fork to
  continue around the sealed pad instead. From 0.33 five steel guardrails follow the outside
  of the loop with a nominal 2.4 m shoulder. The infield and connecting roads stay open.
  A separate `CollisionOnly` mesh follows the beams, with caps only at the ends of each run.
  In headless tests with a temporary westbound start at (199, −178) m the west rail stopped
  the Focus (RSF 55) under both NGP and Physical at roughly 50 km/h.
- **Repeatable runs.** Launch east at x=75 on y=603 (tarmac) or 559 (gravel). After 300 m brake at x=525,
  log entry speed, stopping distance and heading change. Reject runs outside the chosen entry speed
  tolerance. Paired boards count from red 0 to red 200 in 50 m steps from the brake line.
  Allow 200 m to stop and another 77 m before the turnaround. Reset to compare surfaces.
- **Steady turns.** Drive both directions at 15 and 30 m radius about (140, 130) on gravel and
  (140, 340) on tarmac. Compare steering angle and lateral acceleration at matched speed.
- **Drift Bowl.** Follow the dashed line through the inner circuit, sweep around the sealed pad and
  climb through West Bend. Take the right fork back toward the inner circuit. Five amber dashed arcs follow the SVG’s
  clipping zones on the tarmac. The paint leaves the skidpad rings clear and has no collision.
- **Suspension.** Leave the sealed pad to the south. Head east on gravel over the roller (x=330),
  tabletop (465) and big jump (635), or bear right for 107 m of washboard. The big jump has
  a rounded crest and a 50 m landing slope to x=710. That leaves 63 m
  of straight before the turn towards the Hook.
  The gravel braking strip provides a smooth bypass via the turnarounds.
  For a shared measurement window use x=300 to 645 at y=470, 515 or 559 with the same entry speed. Compare
  wheel contact time, peak suspension travel and settling distance. Double orange bands mark each jump
  and both ends of the washboard.
  Single bands mark 10 m intervals beyond the big crest. Posts are visual only.

For a first verification pass, fix the car, setup, tyres, conditions and initial state. Record reference
runs per physics profile once the surface boundaries and geometry are stable. Keep the existing flat
pad tests as controls. The new comparison is how the car settles after each surface change.

## Progress sheet

After each Playground change, commit the track changes, prepare the mixed course below, then run
`scripts/playground-sheet.py "Short description of what changed"` with the development environment
loaded. Use the same output directory each time. The script uses the release viewer and ImageMagick
to capture twenty-seven fixed views, saves the full screenshots and a dated sheet, and updates the history.
The revision identifies the last commit touching the generator or the SVG.

The review folder is `~/rerbr-tracks/playground-progress`. Serve that folder over HTTP or link it
as `progress/` under the LAN gallery root. Bookmark `progress/` for the page or `progress/latest.jpg`
for the single image. The visible page checks for updates once a minute. Keep the generated files local.

## Roadside props

Version 0.31 uses 26 catalogue models in the full local build. The optional additions include
Belgian signs, mixed log stacks and a short guardrail, pasture wire, cattle, a feeder and a tractor,
and a marshal, spectator and concrete barrier at service. Four-metre spans follow the grade between
their endpoints. Each site batches opaque GLB primitives by atlas page, including the separate
JPEG maps on the figures. A 3072 × 3072 page holds 35 maps of up to 512 × 512 plus the cable
colours. The current set needs one page. These props are visual only.

In 0.25 the [Ardennes pack](stage-props.md) supplies 34 placements at the north timber stacks,
the pasture beside the loose pad, the service entrance, the jump lookout and along the power line.
The generator reads ten models, including `line_pole`, from `~/rerbr-tracks/assets/rerbr` when all
are installed. Set `RERBR_PLAYGROUND_PROPS` to the generated pack's `rerbr` directory to require
that set instead. Without the pack the original vegetation stays in place. Once built, the BTB
folder contains the scenery and needs no model library. The props are visual only and sit at least
2.5 m from the road edges. All five groups share one texture.

The transformer beside service connects to eight poles along the median and into the southern
woods. Three cables follow parabolic spans between the GLB pin centres. The static geometry
includes the transformer leads and a conduit into the cabinet. All supports and wires
share a distance band to keep them visible together. The test in `props/power.rs` with the local
pack checks the cable ends and over 6.8 m of clearance along the span crossing the straight.
The mixed course collision file matches 0.24 byte for byte.

## Woodland and field edges

In 0.30 the [four spruces and four hedges](stage-props.md#spruce-and-field-boundaries)
load independently from the local props library. A 56-unit field groups spruce among the
Spa firs and pines. Four views drop to two in the distance. The hedge ribbons follow field
lines in `strips.rs` with gaps for access and a three-unit road setback. Each side samples
five grass heights. Both sets share the existing scenery batches.

`surface::Floor` records root zones during planting. The scanned terrain exposes more of
the Ground023 litter layer beneath broadleaf trees, keeps more green beneath conifers
and fades the dry meadow mix under both. The GPU grass and mixed stage collision file
are unchanged from 0.29.

The local mixed build has 9,472 spruces and 144 hedge faces, counted by atlas UVs
in the exported meshes. One 704 px spruce row fits after four 768 px Spa rows with
64 px gutters. The stage keeps 49 textures and adds 1,152 triangles. In the 90-frame
test with the same viewer, the pasture gate went from 3.71 to 3.73 ms, start from 3.96 to 3.91 ms and
Hook from 4.06 to 4.03 ms. Draw calls stayed at 123, 189 and 145 respectively.

## Gravel colour

Version 0.29 uses pale limestone dust, darker soil in the wheel paths and cooler grey chips.
The gravel scans keep their luminance detail with reduced colour variation. Both sides of the
road edge and the gravel dragged onto tarmac share the same grit. The mixed stage collision
file matches 0.28 byte for byte.

## Ardennes trees

Version 0.28 uses the eighteen [woodland models](stage-props.md#ardennes-trees) when the
full set is installed under the roadside props directory. Missing trees preserve the earlier
Spa or procedural fallback. Broadleaf sites favour alder in wet patches, with other species
grouped by a 46-unit noise field and a 2.2% chance of a broken trunk. The existing tree
setback and clearings still apply. Conifers, shrubs and GPU grass are unchanged.

One 3840 × 4064 atlas serves all eighteen models. Two crossed silhouettes stay at full range.
Trees within 26 plan units (17.3 m) of a road also carry solid trunks and forks in the 150 m
distance band. Broken trunks keep their complete mesh. The mixed stage collision file
matches 0.27 byte for byte.

With the local assets the exported object meshes contain 7,530 living deciduous trees
(1,447 with solid wood) and 168 snags. In the 90-frame test below the start went from
3.92 to 4.66 ms, washboard from 4.18 to 4.14 ms and Hook from 4.14 to 4.02 ms.
Draw calls rose from 156 to 189, 114 to 136 and 123 to 145 respectively.

## Verge plants

Version 0.27 adds the [twelve optional strips](stage-props.md#verge-and-woodland-strips)
as two visual atlases. Four offset bands follow the grass boundary, sampling five ground
heights per strip. The braking and jump lanes keep short grass. Broken stands on the outer
slopes stay visible at distance. Missing models disable the strip pass.

With the local pack the 90-frame test below measured 3.88 to 3.91 ms at the start,
4.16 to 4.20 ms at the washboard and 4.01 to 4.08 ms at the Hook. Draw calls went from
130 to 156, 97 to 114 and 107 to 123 respectively. The mixed stage's 333,527-face collision
file matches 0.26 byte for byte.

Version 0.26 reads the nine `verges::PLANTS` GLBs from the same directory as the roadside
props. Each tuft uses both halves of a 512 × 256 cutout on two tilted cards. All nine share
one atlas. Patches of rushes favour damper ground, yarrow grows in colonies and bracken and
nettles follow the taller stands. The original procedural meadow and optional Spa tufts remain
the fallback for an incomplete set. The separate GPU grass layer is unchanged.

Reducing the extra plants in dense patches removed 108,520 triangles across the mixed stage
with the local bakes. The 90-frame test below gave 3.95 to 3.93 ms at the start, 4.22 to 4.12 ms
at the washboard and 4.06 ms both times at the Hook. The three views kept 130, 97 and 107 draws
respectively. The collision file matches 0.25 byte for byte.

## Scenery performance

In 0.24 two perpendicular tree cards remain at full range. The other two draw within the viewer's
200 m cell band. The nine meadow and verge textures share one atlas. On the same 90-frame test
below, 0.23 to 0.24 draw-only times were 4.22 to 3.89 ms at the start, 4.38 to 4.20 ms at the
washboard and 4.26 to 4.16 ms at the Hook. Draw counts fell from 139 to 129, 103 to 96 and
114 to 107 respectively. The mixed course collision file matches 0.23 byte for byte.

In 0.23 the generator groups grass clumps, small stones and tree cards by the viewer’s 128 m
BTB cells. Keep all faces of each plant or stone together. The viewer measures from the camera
to the group centre and expands the authored `LODOut` bands (`stage/btb.rs`). Grass clumps and
chips draw to 150 m, shrubs and saplings to 250 m. Tall trees keep their full reach. With the
local tree bakes the generator stacks strips into shared textures and indexes each card with
four vertices. The prepared mixed course’s collision file matches 0.22 byte for byte.

Release viewer on the prepared mixed stage at 1920×1080 with `--clouds clear --enhance grass
--frames 90 --profile --screenshot`, using the sheet cameras. Mean draw-only time from 0.22 to
0.23 fell from 6.77 to 4.20 ms at the start, 7.00 to 4.41 ms at the washboard and 5.98 to
4.24 ms at the Hook. These are fixed offscreen views without the live car or mirrors.

## Generate and drive the Playground

The generator reads the ordered paths of the SVG's `lap` group and drift paths
directly. The loop follows the jump lane's height profile. Tests check the start and return
directions, pad surfaces, drift crossings and all three crests. Each pad is about 75 m across.

Version 0.14 converts mesh vertices, spawn and driveline from plan units to metres at export.
The whole compound occupies 44% of the 0.13 area. Wheel spacing, sign dimensions, the big
jump profile and washboard wavelength use real metres. Update the sheet cameras in world metres.

The road curves come from the named paths in the SVG. Keep them in SVG units without transforms.
The generator adds the pads, markings, elevation profiles and an extra 200 m of terrain
on each side. The outer slopes carry seeded groups of conifers and broadleaf trees, visual only.

The generator uses Spa Chevron’s eight four-view tree bakes when the eight model PNG and JSON pairs in
`trees.rs` are present in `~/rerbr-tracks/spa-chevron/cache/trees`. Pass `--tree-cache DIR` to require
a specific cache. Without a local set or an explicit path the generator uses procedural trees.
The three `fir_sapling` pairs replace procedural scrub when present. With those and the four
`shrub_02` bakes, the compound also carries patches of low shrubs. The optional A and D
`#bush` variants fill in denser foliage with a brightness adjustment.
The bakes come from Poly Haven’s CC0 `shrub_02`, `fir_sapling`, `fir_tree_01`, `pine_tree_01`, `tree_small_02` and
`jacaranda_tree` (Rico Cilliers and Rob Tuytel, per the asset folders’ `SOURCE.json`). The stage
contains the crossed tree cards and their textures. The cache stays local.

The ground textures use the Spa catalogue under `~/rerbr-tracks/assets/catalogue/terrain`
when all four ambientCG CC0 scans are present (`material.json` in each folder). `Grass006` blends
into `Ground023` on slopes. `Gravel032` darkens in the ruts and `Asphalt012` supplies the pavement.
In 0.9 the optional CC0 scans `Asphalt021` and `Gravel015` add cracked patches and coarser
stones along the loose shoulders. The generator falls back to procedural tiles if the base set is absent. Texture scale and colour are
visual only. The original collision UVs and material IDs stay fixed.

The rubber arcs in `wear::SWEEPS` follow hand-drawn lines through the drift turns and braking
area. They blend into the flat pavement below the lane paint. Small stones follow the gravel
triangles where their verge weight is high. Both are visual only and use no collision model.

The east loop rises 12 m above the drift circuit on the north ridge and dips 1.33 m below it at the
Hook. Its steepest underlying grade is about 10.4%. Inward camber varies with the turn, capped at 5.5%.
The road, shallow drains and grass banks share a constrained triangulation. The banks taper
away at the access roads. In 0.6 the drain varies along each side, and overlapping fields of
smooth noise shape the banks, folds in the hills and breaks in the tree line. In 0.10 the quarry edges wander independently and the gravel crown varies from 33 to 57 mm.
The two wheel ruts change width and depth independently. Local washouts cut up to 42 mm into
the profile with a raised lip up to 9 mm. The mesh samples the wheel paths every 0.67 m,
halving the interval around washouts. The same depressions expose darker soil in the surface blend.
Paired tyre marks continue across the flat run-ups and run-outs of both suspension lanes.
The gravel strip darkens under braking. These effects use material weights on level panels.
The loose pad has irregular edges and bands of compacted soil around the two measuring rings.
Short grasses follow the inside drift turns, with taller patches outside the bends.
Loose material extends onto the paving at the mixed-surface junctions. The drift circuit,
skidpads and braking strips stay level.

In 0.20 the road beds sit 14 cm above the surrounding turf. The grass mesh drops away from
the existing road datum, preserving the lane profiles. Tarmac has a firm first 40 cm and levels
out by 1.7 m. Gravel eases into the grass over 2.3–3.3 m. Near junctions the higher shoulder wins.
Signs, sight posts and plants sample the same triangles that carry tyre contact.

Grass shading averages the normals of faces sharing a vertex. The quarry uses the Spa track maker’s
position hash and irregular stones (`bankprops`, `a8e4a2972`). From 0.7 planting samples the projected area of each
grass triangle, at one candidate per five square SVG units on average. Each root follows
the slope. Low shrubs start 1.33 m back, stones, tall shrubs and saplings 3.33 m, and trees normally 8 m. The spruce groups along the fast approaches start 4 m back.
The braking boards and the sight line across the big landing stay clear of trees. These props
are visual only.

In 0.16 the same tree and scrub placement runs across the compound and hillside triangles.
Road and pad outlines define the setbacks. Groves cross all four edges of the plan, with
taller conifers and less undergrowth farther up the slopes. The bank dressing test checks
trunks on both sides of each boundary and clearance from the driving surfaces.

In 0.13, a second pair of wheel grooves follows the inside of gravel bends. Local curvature
controls the visible wear and up to 18 mm of extra depth in the shared collision mesh.
The meadow includes small patches of wildflowers. The open gate, concrete blocks and tyre
stacks are visual only. A test checks their vertices against a 0.75 m verge setback.

In 0.12, exposed rock shelves follow the contours of the steep quarry banks, with smaller
fragments on gentler slopes. The optional ambientCG CC0 `Rock022` scan supplies the strata.
The outcrop test checks the actual mesh against a two-unit road clearance. The woodland
edge has shorter trees and saplings, with larger stands of conifers higher on the hills.
None of these props has collision.

In 0.8 the hand-drawn paths in `verges::STANDS` place taller grass and nettles in patches.
They use the plan’s SVG coordinates and interpolate the grass triangles for height, including
the jump banks. The cutouts are visual only and stay visible with GPU grass off. The generator
uses the four `g2_*` and two `n_tall_*` PNGs in `~/rerbr-tracks/assets/catalogue/tufts/cards-v1`
(Poly Haven CC0 `grass_medium_02` and `nettle_plant`, per `SOURCES.md`). Without the full set
it skips this layer. [DirtFish’s gravel shoulder](https://drive.dirtfish.com/wp-content/uploads/2026/01/Home1.jpg)
and [wooded bend](https://drive.dirtfish.com/wp-content/uploads/2022/09/07-22-15-feature.jpg)
are visual references only.

In 0.11 the jump shoulders, braking medians and quarry bends carry procedural clumps of low
grass with seed heads, independent of GPU grass and the local tuft cache. The same field selects
greener or drier stems and blends a fourth turf layer when the optional ambientCG CC0
`Grass004` scan is installed. The jump banks share the road’s loose gravel weight at the seam.
The vegetation and texture weights leave the measured lane profiles unchanged.

On the gravel loop the green layer weight blends the same grit tile across both sides of the
grass seam. The grass material splits after smoothing so `--enhance grass` (on for the progress
sheet) leaves exposed ground around loose stones and on steeper slopes. All three courses set
`whole_track=1` in `[ReRbrGrass]`. The generator marks `yard\grass` for GPU grass and leaves
`yard\grass_short` bare, independent of which route is active. Use a viewer with this setting
(`scripts/playground-sheet.py --viewer target/debug/viewer` for a local test build).

The forward lap uses three chevrons at each of eight bends. The Belgian pair replaces the
procedural set when both GLBs are present. Two 40 m winding-road signs precede the eastern
bends. The fallback chevrons and the paired orange suspension warnings use the Spa track
maker’s board designs (`a8e4a2972`, `props::chevron` and `rally::arrow_board`).

The provisional jumps rise 0.6, 1.5 and 3 m. The washboard has a 2 m wavelength and 25 mm amplitude.

From the repo with the [development data](../docs/development.md) and release binaries available,
run the following in Bash. The generator alone needs no install when run without `--prepare`.
The raw BTB folder keeps its original path, `target/playground/Kiln_Yard`. Use a separate output root
for each variant.

```bash
source scripts/dev-env.sh
cargo run -p rerbr-playground -- "$PWD/target/playground" --replace --prepare
stage="$PWD/target/playground/Kiln_Yard-stage/track-1999999_M"
bin="$PWD/target/release"
"$bin/viewer" "$stage" --car ZR --live "$bin/rbr-standalone" --live --boot     --stage "$stage" --btb 41 --surface gravel --car 2     --ngp-physics "$RBR_NGP_PHYSICS" --data "$RBR_DATA"
```

The mixed course defaults to free roam. Put the generated `Kiln_Yard` folder under the player's
`tracks/` and select **Rally → Stage → Playground (rerbr) → Start**. Search for `free roam` in the picker. The `free_roam=1` key in
`track.ini` applies only to closed circuits. The car starts ready to drive in either direction.
The three distant BTB timing markers stay in the file for compatibility. Free roam ignores them,
the finish zone and pace calls. Elapsed time still runs internally for recovery.

For verification, add `--laps 1` or `--laps open` after the second `--live` to time the 3.587 km
mixed loop. Generate each suspension run
separately to start straight down its lane, or run a fixed speed cap with the autopilot.

```bash
course=jumps  # or washboard or smooth
out="$PWD/target/playground-$course"
cargo run -p rerbr-playground -- "$out" --course "$course" --replace --prepare
stage="$out/Kiln_Yard-stage/track-1999999_M"
speed=30
if [[ $course != jumps ]]; then speed=20; fi
"$bin/rbr-standalone" --boot --btb 41 --surface gravel --stage "$stage" --car 2 \
    --ngp-physics "$RBR_NGP_PHYSICS" --data "$RBR_DATA" --autopilot "$out/run.bin" \
    --top-speed "$speed" --steps 50000 --trace-body --trace-wheels --trace-speed "$out/wheels.txt"
```

The washboard and smooth gravel runs use identical start and end x coordinates at y=515 and 559.
With the 0.22 gravel setup and dry gravel tyres at 20 m/s, NGP car 2 over world x=300–365 m showed
40.5 versus 1.7 mm peak-to-peak front-left strut travel (`tfl`) and 3.68 versus 0.54 kN standard
deviation in wheel load (`fl_fz`).
The 2 m ribs excite the suspension at about 10 Hz.

The jumps run from x=175 to 717.5 and the washboard run from x=293 to 622.5, each with another 55 m
of driveline. NGP car 2 finished both at the caps above. In 0.15 the 3 m jump rounds the last 6.5 m of
takeoff, rolls into the descent over 26 m, holds a 10.7% downslope for 6 m and blends back
to level over 18 m. With car 2 at caps of 25, 30 and 36 m/s the peak front-left loads
from 2 m before to 52 m after the crest fell from 5.4, 15.2 and 29.3 kN to 5.0, 6.7 and
9.9 kN respectively (maximum `fl_fz` in the trace for world x=421.33–475.33 m).
The trace can retain the last tyre load in flight, so a positive value alone does not establish contact.

Level paving uses 13.33 m tiles to avoid sparse BTB collision regions. `--prepare` checks the exported
face count against the mesh. The 0.22 mixed course exports 333,527 collision faces. The fullest
cell uses 62,373 of 65,536 corners. Probes at ±0.75 m found no missing or stacked ground on the
mixed, washboard and smooth routes. The SVG route buttons remain planning overlays.
Dedicated drill resets are pending.

## Alternative 05 · [Twin Arc](twin-arc.svg)

Original 1,000 × 650 m site. Start at (500, 340) facing northwest. The tarmac figure eight
crosses on the open apron and wraps around the sealed and loose pads at (260, 340) and
(740, 340). Keep the access crossings paved. The outer gravel lap takes the jumps at
x=420 and 580. The mixed lap cuts back through the apron and takes the washboard fork
from x=420 to 580. The braking runs retain the same eastbound marks on opposite sides
of the site, gravel at y=50 and tarmac at y=600.

## Headless verification

Run `scripts/playground-check.sh` to build the mixed verification route and drive the repository Golf
with the physical car model, an empty data folder and no RSF or NGP installation. The command checks for a
finish and a nonempty trace. A failed drive leaves its log and trace under `target/playground-tests/`.
The verification line follows the free-roam lap, with a timed finish 55 m before spawn so the driver
has room to slow down. The player version remains free roam.

`scripts/playground-stage.sh [verification|smooth|washboard|jumps]` prints a prepared stage stem.
Each course has its own cache, keyed by the generator and script. Local Spa and catalogue assets
are omitted. The NGP car round-trip checks use the tarmac start and the smooth gravel lane for
short straight runs. The spec comparison still accepts explicit RSF IDs with `-t "504 568"`.

For the paired comparison, run `scripts/playground-stage.sh` first, then use
`rbr-standalone --boot --car-tests --ct-tests stage --top-speed 20 --car-pack DIR --car-model FILE.sgc --ngp-physics FILE --data DIR`.
This requires an NGP pack and physics data. With the VW Golf II GTI 16V GrpA pack on the 0.38
route, both drivers reached 3,531.06 m with the 20 m/s cap. Physical took 238.79 s and NGP took
239.52 s, with 0.58 km/h RMS speed difference and all seven metrics within tolerance.

`scripts/gate.sh` runs the repository-only Golf on all four courses and compares two mixed-loop
traces byte for byte. `data/playground-gate.csv` holds the finish, speed, line tracking, braking,
cornering, suspension and jump tolerances. The initial limits use the 0.38 verification route
driven at 20 m/s on the mixed, smooth and washboard courses and 30 m/s on the jump course.
