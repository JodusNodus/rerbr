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
  road families' surfaces, `rerbr_water::family`: tarmac hard, gravel and dirt loose). Each cell: wetness 0..1, water
  depth above the texture's tops (m), the road's own relief (ruts, potholes), road and loose flags, its height.
- Dry weather builds no map: nothing changes there.

Build (per cell, in order):

1. Rasterise the road triangles (topmost under the cell's centre): height and surface.
2. Relief below the collision surface (the mesh has no ruts or potholes): wheel-track ruts by the distance to the road's
   edge, potholes, unevenness and lower edges, by kind and wear (worn more, new less).
3. Fill the hollows (priority flood) with the road's edges as outlets (a loose road's berm holds a little): the puddles,
   depth capped.
4. Route the rain over the filled surface (multiple flow directions; flats by the flood's order): each cell's upstream
   area, the drainage length.
5. Film by Gallaway's equation (Gallaway et al. 1979, TTI: water film depth from texture depth, drainage length, rain
   intensity and slope) on tarmac; none on loose roads beyond the ruts' and potholes' water.
6. Wetness: wet weather soaks every road (1). Damp: about NGP's damp level, drier on exposed crowns and in tarmac's
   wheel tracks, wetter near water, along the low edges and in shade-sized patches; puddles only in the deepest
   hollows, shallower.

## The physics

- A wheel's surface takes the map's wetness on road tags: each tag's record is its family's dry, damp and wet records
  blended at that wetness (`Family::at`), then the two tags blended as before. Off the road, the tag's own record.
- NGP car (our tyre set): the wheel's material words before NGP's tyre step, so NGP's grip, wet slope and wear take the
  local wetness; the depth reaches our tyre in `ForceInput`.
- Physical car: `GroundHit::water_depth` and `WorldQuery::surface_at` (the stage world's family blend at the hit).
- Our tyre: the partial hydroplaning (`brush::partial_lift`) on the map's depth in place of the uniform 0.7 mm film;
  the thin film's loss stays on the wetness (its calibration). Standing water adds the displacement drag
  1/2 rho C_D b h v^2 (C_D 0.75, ESDU 83042), b the tread width, from 1 mm deep.

## The renderer

- The viewer builds the same map and uploads its tiles. Puddles, the film's thickness and the damp road's patches come
  from it; the shader adds only the sub-cell detail (rims, ripples, stones). Spray and sound take the depth.
