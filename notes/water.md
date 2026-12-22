# Water on the roads (ours)

One water map per stage and weather (`crates/rerbr-water`) says how wet each spot of a road is and how much water stands
on it. The physics of our tyre models and the renderer both read it, so the puddles you see are the puddles you drive
through. User decision 2026-12-21: the map drives grip for the NGP car under our tyre (`experimental`, `ngp-brush`,
`experimental-path-full`) and for the Physical car. It replaces the renderer's own puddle placement. No drying over time
yet. NGP's own physics (the default profile, the gate) never reads it.

## The map

- Built from the stage's `.col` triangles and the weather's `.mat` entry alone (`rerbr_water::build`), deterministic: the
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
- Retail (`tests/retail.rs`, every map, damp and wet): standing water (> 2 mm) under 30 % of any road. Wet, normal
  wear: tarmac 41_M 0.39 %, film p50/p90/p99 0.08/0.41/1.08 mm on the 34 % of cells above the texture, 417_M 0.43 %
  (film on 71 %, p50 0.15 mm); gravel new / normal / worn: 21_O 6.6 / 10.7 / 13.8 %, 607_O (hilly) 2.8 / 4.7 / 6.5 %;
  54_O 15.0 % (its built-in dip holds a 30 cm pond). Damp: wetness p10/p50/p90 0.21/0.31/0.50 on 41_M, 0.13 %
  standing.

Build (per cell, in order):

1. Rasterise the road triangles (topmost under the cell's centre): height and surface. Keep the road's cells only
   (two passes dropping a cell with under 4 road neighbours of 8, then regions under 4 m²): where a verge's layers
   overlap at one height the topmost flickers between road and grass from cell to cell (417_M: half its "road" cells),
   and each lone cell held its berm's water (most of 417_M's standing water).
2. Relief below the collision surface (the mesh has no ruts or potholes): wheel-track ruts by the distance to the road's
   edge, on a loose road hollows along them (up to 50 mm, dips of 1-3 m: strings of puddles in the tracks even on a
   grade; without them a hilly gravel stage held 2 %), potholes (gravel 0.15 a 16 m² square), unevenness and lower
   edges, by kind and wear (worn more, new less).
3. Fill the hollows (priority flood) with the road's edges as outlets (a loose road's berm holds a little): the puddles,
   depth capped.
4. Route the rain over the filled surface (multiple flow directions; flats by the flood's order): each cell's upstream
   area, the drainage length.
5. Film: the more of Gallaway's sheet flow (Gallaway et al. 1979, TTI: water film depth from texture depth, drainage
   length, rain intensity and slope) and the running water by Manning's equation for a wide channel (n 0.015 tarmac,
   0.03 gravel, Chow 1959) over the texture (tarmac's tops; half a loose road's stones, a rut's bed being compacted
   fines), capped at 6 mm: Gallaway's fit is for a lane's short paths, the routed rain gathers into the ruts and along
   the low edge (a rut 50 m down a 3 % gravel grade at 6 mm/h about 3 mm). Rain 6 mm/h for every wet stage.
6. Wetness: wet weather soaks every road (1). Damp: about NGP's damp level, drier on exposed crowns and in tarmac's
   wheel tracks, wetter near water, along the low edges and in shade-sized patches; puddles only in the deepest
   hollows, shallower.

## The physics

- A wheel's surface takes the map's wetness on road tags: each tag's record is its family's dry, damp and wet records
  blended at that wetness (`Family::at`), then the two tags blended as before. Off the road, the tag's own record.
  Wet weather's wetness is 1 everywhere, so there the map acts through the depth alone; damp is where the grip is
  patchy.
- NGP car (our tyre set): `CWheel::Unk9900`'s blend (`blend_tags_wet`, at the probe's contact point) takes the mixed
  records, so NGP's grip, wet slope and wear take the local wetness; the depth reaches our tyre in `ForceInput`. Under
  NGP's tyre the blend is the original's (`Models::water_at` reads the map only with a tyre model set): the gate's drive
  is unchanged, and `the_water_map_moves_the_car_under_our_tyre_alone` (rbr-standalone) checks both on 21_O damp.
- Physical car: `GroundHit::water_depth` and `WorldQuery::surface_at` (`StageWorld`'s family blend at the hit).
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
- Standing water's displacement drag 1/2 rho C_D b h v^2 (C_D 0.75, ESDU 83042 via NLR-TP-2001-242), b the tread width,
  faded in over 0.5-1.5 mm: 1.16 kN at 20 mm, 0.2 m, 100 km/h. A moment on the wheel, as the rolling resistance (a
  patch force on a free wheel gives no net drag), not heat in the tyre.
- Versions raised (2026-12-21): experimental 0.3.3, ngp-brush 0.1.2, experimental-path-full 0.1.3, physical 0.1.22.
  The pinned drive is dry: its hashes are unchanged.

## The renderer

- The viewer builds the same map (`Stage::water`) and uploads it as one storage buffer (`renderer::water_map`: page
  table, tile base heights, a word per cell: depth in 16 µm steps, relief in 2 mm steps to 30 mm, the damp road's
  wetness or in wet weather (wetness 1 everywhere) the halo about standing water (1 at 1 mm deep to 0 1.2 m out), height
  in 0.1 m steps). `map_water` in `water.wgsl` blends the four cells about a pixel as the physics does, ignoring cells
  more than 1 m above or below it (bridges), read up to 15 cm off the pixel by noise so the cells' shores come out
  ragged (the physics reads the point itself).
- Puddles: the depth from 1.0 to 2.5 mm, frayed by ±0.8 mm of the rim's noise, damp and wet alike; a loose road's
  darker margin from 0.25 mm, over the halo in wet weather (the soaked mud about a puddle) and in its wheel tracks
  and its low ground (relief 5 to 14 mm: the ruts' compacted fines and the lower patches hold the water; 0.8 of the
  margin wet, 0.5 damp). Wet tarmac's film thickness by the depth (0 to
  0.45 mm), ±0.05 by the film's patches. Damp: the film, the tarmac's sheen and its extra darkness by the map's wetness
  (drying 0.18 to damp 0.45, soaked toward the puddles 0.5-0.9). Off the map the film keeps its noise and no water
  stands. Replaced: the noise puddles (`puddle_shape`), the gravel's wheel-track water (`rut_shape`) and the vertex
  lowness (`puddles::Heights`).
- Checked (2026-12-22, `/tmp` shots against main's): a free camera over 607_O's deepest cells shows their water in the
  rut and along the edge, where the map holds it; wet gravel shows potholes and strings of hollows in dark tracks, each
  puddle in its soaked mud, in place of the noise's long rut sheets (main's look; the map runs water down a rut only
  where a grade gathers it); wet tarmac (417_M's bends) glossy sheets where the water gathers and duller drained
  stretches, where main had noise patches; damp Luceram's film patchy by the map. From above a puddle is near white
  under an overcast sky (`PUDDLE_REFLECT` 0.55, tuned for the chase's grazing view; unchanged). 417_M's gravel spill
  decals stay dry, as on main. Same-binary shots are pixel-identical.
- Spray and sound: the wheel's standing water is the map's depth at the patch (1 to 8 mm to a full splash, any road,
  damp too); wet tarmac's film splash by the film's depth (0.6 to 1 of it). Replaced: the CPU copy of the noise
  puddles.
