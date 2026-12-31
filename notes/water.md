# Water on the roads

One map per stage and weather says how wet each spot of a road is and how much water stands on it
([`rerbr-water`](../crates/rerbr-water/src/lib.rs)). The physical car and the renderer read the same map, so the puddles
you see are the puddles you drive through. NGP's physics never reads it.

Two weathers have a map, and their meaning is the owner's. Damp is some puddles, damp spots and dry road where that
makes sense. Wet runs from damp to saturated, with many puddles, high spots damp and low ones gathering water. Dry
weather has no map, and a stage without tarmac, gravel or dirt has an empty one. Nothing dries over time.

## The map

The physics process and the viewer each build it, from the stage's `.col`, `.mat` and `.trk` alone. The same files give
the same cells, bit for bit. Its noise is seeded by where the road lies, because two BTB stages can share a stage number.

Each cell is 0.25 m square and holds a wetness from 0 to 1, the depth of water over the texture's tops, the road's relief
and its height. The map covers the roads near the stage's drive line. Past 1 km² of road the stage gets no map.
[`build.rs`](../crates/rerbr-water/src/build.rs) has every number and what it rests on. In order it does this:

1. Lays the collision mesh's road on the cells and drops specks of road, which would each hold a puddle of their own.
2. Adds what the mesh has no triangles for: ruts, hollows in them, potholes, settled dips, broken edges. More on a worn
   road, less on a new one.
3. Fills the hollows up to where they spill over the verge's lip. Those are the puddles.
4. Runs the rain over the filled road, so each cell knows how much road drains through it.
5. Works out the film from that: Gallaway's sheet flow or Manning's running water, whichever is deeper.
6. Sets the wetness from the water gathered and from patches of noise. On a damp road trees keep the ground wet. Only
   trees in the `.trk` count, so a stage without them there dries as an open road, and rock cuttings shade nothing.

`cargo run --release -p rerbr-water --example water_map -- STAGE.col normal wet OUT` draws a stage's map and prints how
much of the road stands under water.

## What the physics takes

- **Friction** comes from the ground's dry, damp and wet records, blended at the map's wetness. Off the road the ground
  keeps its own record.
- **Depth** comes on top of the film the wet grip is set with (0.7 mm at wetness 1). Where the map holds none the tyre
  grips as on any wet road. More water costs grip with speed, and more on a worn tread
  ([`wet_speed_factor_at`](../crates/rerbr-tyre-model/src/brush.rs)). Gravel and snow tyres lift too, in water deeper than
  their tread.
- **Drag** of standing water pushes the car at the wheel's centre. It turns no wheel, because pressure on a round tyre has
  no arm. It falls again past the speed where the tyre rides up.
- **The wheel behind** meets a tenth of the depth while it rolls in the front wheel's track
  ([`wake.rs`](../crates/rerbr-car-physics/src/wake.rs)).

A planing wheel keeps its speed here, where a real one spins down.

## What the renderer takes

- The viewer uploads the cells as one buffer ([`water_map.rs`](../crates/rbr-render/src/renderer/water_map.rs)).
  [`water.wgsl`](../crates/rbr-render/src/water.wgsl) blends the four cells around a pixel as the physics does, and reads
  up to 15 cm to the side so that a shore is ragged.
- Wetness sets the film and how dark the road is. Depth sets the puddles, and in a gravel road's ruts a thinner sheet
  shows. The thresholds stand in the shader.
- Off the map the film follows noise and no water stands.
- Spray and the splash's sound use the depth under each wheel.
