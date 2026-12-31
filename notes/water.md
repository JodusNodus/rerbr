# Water on the roads (ours)

One water map per stage and weather (`crates/rerbr-water`) says how wet each spot of a road is and how much water stands
on it. The physical car and the renderer both read it, so the puddles you see are the puddles you drive through. User
decision 2026-12-21: the map drives grip for the physical car (and for the NGP car under our tyre, until the
experimental profiles were retired, 2026-12-22). It replaces the renderer's own puddle placement. No drying over time
yet. NGP's physics (the gate) never reads it.

## The map

- Built from the stage's `.col` triangles, the weather's `.mat` entry and its `.trk` (drive line, trees) alone (`rerbr_water::build`), deterministic: the
  physics process and the viewer each build it and get the same cells. Seeded by where the road's tiles lie, not by
  the stage's number (a BTB stage's number is its sky's map), so a stage keeps its puddles from run to run.
- Cells of 0.25 m in 64 x 64 tiles over the physics frame's ground plane (x, y; z up), only where a road lies (the
  road families' surfaces, `rerbr_water::family`: tarmac hard, gravel and dirt loose) within 15 m across and 8 m up or
  down of the `.trk`'s drive line (`rerbr_water::driveline`). A converted stage's terrain is often road to the
  collision (Cauterets' 5.8 km² of `Tarmac`): with the corridor 45 000 m², Haanja 267 000, Cueva Santa 253 000 (2.5 s).
  Past 16M cells (1 km²) the stage gets no map. Each cell: wetness 0..1, water
  depth above the texture's tops (m), the road's own relief (ruts, potholes), road and loose flags, its height.
- Dry weather builds no map, and a stage without road families (snow) an empty one: nothing changes there.
- Build time (release): 0.4-0.7 s a typical stage, 1.9 s the largest (61_M, 235 000 m² of road); the standalone builds
  it at boot for the profiles that read it, the viewer beside the stage's load.
- What the weathers mean (user, 2026-12-22): damp is some puddles, damp spots and dry where it makes sense; wet runs
  from damp to saturated, many puddles, high spots damp and low ones gathering water.
- Retail (`tests/retail.rs`, every map, damp and wet; `examples/water_map` prints these), normal wear:

  | Stage | Damp: dry / damp / wetter / saturated | Wet: damp / wet / saturated | Puddles damp, wet (one per m of road) | Standing wet |
  | --- | --- | --- | --- | --- |
  | 41_M tarmac | 12 / 70 / 18 / 1 % | 13 / 62 / 25 % | 42, 23 | 1.1 % |
  | 42_M tarmac (well drained) | 10 / 66 / 23 / 1 % | 25 / 66 / 9 % | 121, 68 | 0.4 % |
  | 417_M tarmac (no trees in its collision) | 15 / 74 / 10 / 0 % | 8 / 53 / 40 % | 65, 37 | 0.8 % |
  | 21_O gravel | 7 / 40 / 44 / 8 % | 16 / 75 / 9 % | 3, 3 | 11 % |

  Wetness bands: dry under 0.05, damp to 0.5, wet to 0.95. Gravel 607_O wet 4.8 % (one puddle per 5 m; its ruts,
  relief over 15 mm, hold water over 1 mm in 21 %), 54_O 16 % (its built-in dip holds a 30 cm pond); new wear about
  half the standing water, worn about 1.3 times. Damp by the trees: 61_M (open) 19 % dry, 607_O 9 %.

Build (per cell, in order):

1. Rasterise the road triangles (topmost under the cell's centre): height and surface. Keep the road's cells only
   (two passes dropping a cell with under 4 road neighbours of 8, then regions under 4 m²): where a verge's layers
   overlap at one height the topmost flickers between road and grass from cell to cell (417_M: half its "road" cells),
   and each lone cell held its berm's water (most of 417_M's standing water).
2. Relief below the collision surface (the mesh has no ruts or potholes): wheel-track ruts by the distance to the road's
   edge, on a loose road hollows along them (up to 50 mm, dips of 1-3 m: strings of puddles in the tracks even on a
   grade; without them a hilly gravel stage held 2 %), potholes (gravel 0.15 a 16 m² square, tarmac 0.005 / 0.03 /
   0.08 by wear), unevenness and lower edges; on tarmac settlement dips (7 mm, 1-3 m: birdbaths on the flat) and
   broken edge pockets (40 mm, 1-4 m along, 0.7 m in: the water running down the edge stands in them on a grade, the
   common wet-tarmac puddle); by kind and wear (worn more, new less). Tarmac's texture varies ±30 % over 25 m patches
   (repairs, worn and fresher stretches), so its film does.
3. Fill the hollows (priority flood) with the road's edges as outlets at the collision surface (less half the edge
   sag) plus the verge's lip (10 mm tarmac, 25 mm gravel, broken in places): the puddles, depth capped. An outlet at
   the cell's own lowered surface let every edge pocket drain.
4. Route the rain over the filled surface (multiple flow directions; flats by the flood's order): each cell's upstream
   area, the drainage length.
5. Film: the more of Gallaway's sheet flow (Gallaway et al. 1971, TTI: water film depth from texture depth, drainage
   length, rain intensity and slope) and the running water by Manning's equation for a wide channel (n 0.015 tarmac,
   0.03 gravel, Chow 1959) over the texture (tarmac's tops; half a loose road's stones, a rut's bed being compacted
   fines), capped at 6 mm: Gallaway's fit is for a lane's short paths, the routed rain gathers into the ruts and along
   the low edge (a rut 50 m down a 3 % gravel grade at 6 mm/h about 3 mm). Rain 6 mm/h for every wet stage.
6. Wetness, from how much of the routed rain passes a cell (log of the drainage length from 0.5 to 30 m: 0 on a crest
   or the crown, which take their own rain alone, 1 in a sag, along the low edge, in a rut) and patches of noise at
   15, 5 and 1.5 m. Wet: 0.3 (damp, draining as it rains) to 1 by 0.2 + 0.7 of the gathering + the patches; saturated
   wherever water stands over the texture (to 0.2 mm) and within 1.2 m of a puddle. Damp: the family's damp level
   (0.25) times 1.1 of the gathering + 1.6 of the trees' shelter + 2.4 of the patches, dry where that falls to 0
   (exposed crests and crowns, open stretches, drying patches), drier in tarmac's driven tracks, wetter along the low
   edges, soaked within 1.5 m of a puddle; puddles only in the deepest hollows, shallower. Shelter: each tree of the
   `.trk`'s collision meshes (`Tree_Large`/`_Medium`/`_Small`, reach 10/7/5 m times its scale) hides up to 0.25 of
   the sky, a Gaussian of the distance to its trunk, from no more than 6 m below the road: a forest road about 0.6,
   an open one 0 (607_O p25/p50/p90 0.12/0.37/0.70, 54_O's 0.01/0.07/0.23). Stages whose trees are not in the
   collision (417_M) take none; banks and rock cuttings are not counted.

## The physics

- A wheel's surface takes the map's wetness on road tags: each tag's record is its family's dry, damp and wet records
  blended at that wetness (`Family::at`), then the two tags blended as before. Off the road, the tag's own record.
  Both weathers are patchy: wet's high spots take records between the damp and the wet ones (grip as a damp road's
  there), damp's dry spots the dry record.
- Physical car: the boot builds the map (`Race::water_map`, `--physics physical` only) and the runner holds it
  (`Runner::set_water`); `StageWorld`'s ground hits take the map's wetness and `GroundHit::water_depth`, and
  `WorldQuery::surface_at` the family blend at the hit (`a_hit_on_the_map_s_road_takes_its_wetness_and_water_and_off_it_keeps_its_own`).
- Our tyre (`brush::wet_speed_factor_at`): the map's depth is water on top of the film the wet calibration counts (W
  times 0.7 mm), so where the map holds none (most of a tarmac road: Gallaway's film over the texture's tops is near 0
  at 6 mm/h on short drainage paths) the factor is the old one and every calibration holds. More water costs grip at
  speed: the thin film's loss follows Reimpell & Sponagel's curves against the film (0.2 / 0.5 / 0.7 / 1 mm: 0.0014 /
  0.0058 / 0.0074 / 0.0097 per m/s, held past 1 mm) and the tread's partial hydroplaning takes the whole film. Taking
  the depth in place of the film (to 2026-12-22) left a worn tyre without its calibrated hydroplaning on most of a
  road (20 % tread at 140 km/h 0.91 against 0.71). Along the drive line (on it and 0.9 m either side), wet, normal
  wear, at 100 km/h: 417_M new tread 0.946-0.959 (p1-p90, mean 0.952 against the old 0.959), 20 % tread 0.71-0.87
  (mean 0.83 against 0.87); 41_M mean 0.956; 44_E and 42_M (no film over their texture on the line) the old factor
  within 0.005; at 50 km/h no change but in deep puddles. Damp: the grip by the wetness, 41_M's line p10/p50/p90
  0.21/0.31/0.52. Deep water is the fit carried past its 0.2-1.5 mm films: a
  new tyre keeps 0.88 / 0.69 at 100 km/h in 10 / 20 mm, one worn to 1.6 mm 0.34 at 80 km/h in 10 mm (ADAC: worn
  tyres aquaplane from 60-70 km/h in 8 mm).
- Standing water's displacement drag 1/2 rho C_D b h v^2 (C_D 0.75, EASA NPA 14/2004, AMC 25.1591 7.1.2), b the tread
  width, faded in over 0.5-1.5 mm. Since 0.1.46 it pushes the car at the wheel's centre (`Force::water_drag`): pressure on a
  round tyre turns no wheel. Before, it was a moment on the wheel, a brake that took no more than the patch's grip: at 40 m/s
  in 20 mm (Golf, wet tyres) full braking slowed the car less than coasting (0.29 g against 0.33) and a wheel in a deep
  puddle stopped. Now 0.56 and 0.29 g. Past the hydroplaning speed (90 km/h, `V_TOTAL`) the force falls as 1/v, the tyre
  riding up on the water (NASA TN D-2056 figs. 16-17, NLR-TP-2001-204, AMC 25.1591 fig. 1): 0.94 kN at 20 mm, 0.2 m and
  90 km/h, 0.59 at 144.
- A wheel in the track of the one ahead meets a tenth of the depth (`rerbr-car-physics` `wake.rs`, 0.1.47), for the drag and the
  grip: with one wheel behind the other the front one displaced "most, if not all" of the water and the pair dragged under half of
  two in their own paths (NASA, NTRS 19660021919); the tenth is a guess. A car sliding out of its front tracks meets
  it whole.
- Gravel and snow: water deeper than the tread lifts the tyre as on tarmac (`partial_lift`, 0.1.47): in 20 mm a gravel tyre keeps
  its grip at 30 km/h and under 0.8 of it at 100. Not modelled: a planing wheel spinning down.
- Version raised: physical 0.1.22.

## The renderer

- The viewer builds the same map (`Stage::water`) and uploads it as one storage buffer (`renderer::water_map`: page
  table, tile base heights, a word per cell: depth in 16 µm steps, relief in 2 mm steps to 30 mm, wetness 0-255,
  height in 0.1 m steps). `map_water` in `water.wgsl` blends the four cells about a pixel as the physics does, ignoring cells
  more than 1 m above or below it (bridges), read up to 15 cm off the pixel by noise so the cells' shores come out
  ragged (the physics reads the point itself).
- Wetness, damp and wet alike on the map: no film nor soak where it is dry (under 0.02 to 0.1), the damp film to 0.45,
  soaked to the wet road's film from 0.5 to 0.9; a loose road's film darkens it damp too (`FILM_DARK`, before only
  wet), and its ground soaks by the wetness from 0.02 to all of it at 0.4 (`LOOSE_SOAK`: soil darkens most over its
  first moisture, Lobell and Asner 2002), so its damp patches read dark beside the dry (before, a damp gravel road
  on the map looked dry).
- Puddles: the depth from 1.0 to 2.5 mm, frayed by ±0.8 mm of the rim's noise, damp and wet alike; in a loose road's
  ruts from 0.3 to 1 mm (±0.35), so the water running in them shows as broken strings along the tracks. They reflect
  by water's Fresnel (F0 0.02 to 0.9 grazing; was 0.55 head on, near white from above); a loose road's is turbid,
  the road's hue at albedo 0.04, 0.3 grey, over its dark bed from 2.5 to 12 mm (a shallow rim shows the bed). A loose
  road's darker margin from 0.25 mm, damp too, over its saturated ground (wetness 0.8 to 1: the soaked mud about a
  puddle, where the rain gathers) and its low ground (relief 5 to 14 mm: the ruts' compacted fines and the lower patches hold the
  water; 0.8 of the margin wet, 0.5 damp). Wet tarmac's film thickness by the depth (0 to
  0.45 mm), ±0.05 by the film's patches. Damp: the film, the tarmac's sheen and its extra darkness by the map's wetness
  (drying 0.18 to damp 0.45, soaked toward the puddles 0.5-0.9). Off the map the film keeps its noise and no water
  stands. Replaced: the noise puddles (`puddle_shape`), the gravel's wheel-track water (`rut_shape`) and the vertex
  lowness (`puddles::Heights`).
- Checked (2026-12-22, `/tmp` shots against main's): a free camera over 607_O's deepest cells shows their water in the
  rut and along the edge, where the map holds it; wet gravel shows potholes and strings of hollows in dark tracks, each
  puddle in its soaked mud, in place of the noise's long rut sheets (main's look; the map runs water down a rut only
  where a grade gathers it); wet tarmac (417_M's bends) glossy sheets where the water gathers and duller drained
  stretches, where main had noise patches; damp Luceram's film patchy by the map. From above a puddle is near white
  under an overcast sky (`PUDDLE_REFLECT` 0.55; Fresnel's since 2026-12-22: grey-brown from above, the sky toward the
  distance). 417_M's gravel spill decals stay dry, as on main. 2026-12-22, 607_O: damp patches dark beside dry
  stretches, puddles in their soaked ring, wet ruts' water in strings. Same-binary shots are pixel-identical.
- Spray and sound: the wheel's standing water is the map's depth at the patch (1 to 8 mm to a full splash, any road,
  damp too); wet tarmac's film splash by the film's depth (0.6 to 1 of it). Replaced: the CPU copy of the noise
  puddles.
