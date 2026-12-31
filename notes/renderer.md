# Renderer and visual systems

`crates/rbr-render`: the wgpu renderer, the driving window (`viewer`) and every visual system. Module map:
[crates/rbr-render/README.md](../crates/rbr-render/README.md). Cameras, HUD, live mode and the launcher:
[cameras-hud-launcher.md](cameras-hud-launcher.md). Sound: [sound.md](sound.md). File layouts: [formats.md](formats.md).
A constant's ground stands beside it in the code; this note holds what the code cannot show at a glance.

## How a frame is made

The renderer reads the physics' state and payloads after a step and writes nothing back. Its inputs are the recording
frame and the live records (`rbr_recording` documents CAR1, PTC1, PEV1, DET1, CLK1, DOR1). A playback takes its particle
payloads from the file `RBR_PARTICLE_EVENTS` names, else it has none. Presentation clocks step 7 ms a payload period; a
live answer of several periods is one game frame.

One view, in order (`Renderer::render_view`, `renderer/frame.rs`; the `--profile` spans carry these names):

1. Targets at the render scale. Below 100 % the temporal resolve writes the output's size.
2. The view's projection is jittered. The sun's cascades are fitted to every view of the frame, and the layers due are
   chosen. Grass tiles are streamed, the crew skinned in compute.
3. The sun's shadow maps are recorded on their own thread and submitted before the first pass that reads them.
4. Sky tables, particles, glass and effects are prepared. Dials are drawn. The large writes go through one staging belt
   (`uploads.rs`), submitted before anything reads them.
5. First view only: the clouds, the surroundings and one reflection cube face, the mirrors, the road meter.
6. The scene: the car's shadow layers with their range and ground map, the grass in compute, the depth prepass of the
   opaque draws, the occlusion cull, ambient occlusion and the sun's mask, then the lit draws: opaque, sky at depth 0,
   backdrop, blended.
7. Screen reflections and their composite. The car's glass, in the cockpit, goes in after the rays are traced and before
   the composite: the depth under it is the stage's, so a ray that met the stage there would read the glass's colour.
8. Motion vectors, then the fog volume (lit in froxels of the unjittered view).
9. The temporal resolve or upscale. Rain and particles go over it: they have no depth, and the history cannot carry
   them. When upscaling they go into the frame after a copy of it, and only their difference is added.
10. Motion blur (opt-in), then the post pass: the fog's march over the frame, the exposure meter, the glare chain, the
    composite (tone, grade, sharpening, dither). HUD and menus last, after the curved panel's warp.

Conventions:

- Data comes only through `rbr-formats`. `RBR_DATA` is the retail install; `RBR_PATCH` (1.02's `Main_group`) overrides
  it file by file.
- `coords.rs` is the one place where axes turn. Stage positions stay as stored: left-handed, y up. Depth is reversed
  with no far plane, so 0 is infinity. Front faces are clockwise. Vertex colour is D3DCOLOR (B, G, R, A). Colours are
  display values in a plain 8-bit surface, as in D3D9; there is no sRGB conversion.
- Physics is z up: `stage = (x, z, y)`. A car model's front is `-z` and `+x` its left; `model_to_body` is a mirror, so
  that model to stage is a proper rotation. A part sits at `F * P * v`: `F` its node's chained world, `P` the 14-word
  transform `T * R1 * R2 * S * R2^-1` (`HH_H7ReadTransform` 0x1000c7a0, `coords::part_to_car`).
- Stage positions are `@invariant` in the vertex shaders. Without it the lit draws' `Equal` depth test fails on Vulkan.

Pipelines and shaders:

- Pipelines are specialised by override constants (`renderer/pipelines.rs` `PipelineKey`), so each carries only the code
  it runs. Dead code still holds registers: on Apple GPUs it spilled 200 to 470 bytes a thread, and taking it out made a
  chase frame three times as fast there. A pool compiles them (`RBR_PIPELINE_THREADS`, default 4): a stage has 15 to 40
  of about a second each, and a thread needs about 0.35 GB.
- Every lit pipeline sets `CABIN` on both stages: the vertex stage decodes the vertex by it.
- WGSL that shaders share is a file joined in front of theirs: `colour.wgsl`, `froxels.wgsl`, `vertex_words.wgsl`. Wgpu
  objects are made through `gpu_util`; a pass that differs keeps the long form.

What breaks on one platform only:

- `shader_check.rs` puts every module and override set through naga to SPIR-V as wgpu's Vulkan backend does.
- A `smoothstep` with reversed edges is undefined on Metal.
- Hashes are Hoskins's "Hash without Sine". A sine hash's large arguments differ between Metal and RADV, and with them
  the ground's detail and the exposure.
- Small arrays indexed in a loop are written out: Metal keeps them in memory.
- An entry point reads `instance_index` itself. naga's HLSL adds DX12's first instance only there, not in a function the
  entry point passes its input to; without it the car's parts stand at the stage's origin on Windows.
- Windows ships DXC (`dxcompiler.dll`, `scripts/package.sh`). FXC's shaders crash the live drive under WARP.
- wgpu checks the sampled textures of a stage at the pipeline layout: the device asks for the adapter's limit, as the
  reflections read more than 16.
- A surface cannot be configured while another thread submits: `present::configure` reports it and the window tries
  again next frame.
- A hidden macOS window has no drawable: the frame runs undrawn, at most every 16 ms, and the live process steps on.
- A storage binding holds at most 128 MiB on RADV.
- A NaN spreads through every history. So the froxel map keeps only finite values, a beam is held off 0, and the moon's
  height too (Mesa on Intel drops the clamp in `sqrt(clamp(..))`).
- The window keeps its wgpu instance to the process's end, and shots, videos and headless runs set `DISABLE_MANGOHUD=1`:
  a Vulkan layer unloaded or still running at the exit handlers crashes the process.

### Settings

`Enhance` (`renderer/enhance.rs`) holds what a player can choose; `viewer --help` lists the flags. Names that are gone
are accepted and ignored, because saved replays carry them.

The launcher's presets differ by detail, cockpit light, grass, relief, wet roads, windscreen water and how often and how
sharp the cube and mirrors are drawn (`rbr-launcher/src/graphics_page.rs`). Low switches the live cube off: paint and
glass reflect the probes made at load. A discrete GPU starts at High, an integrated one at Medium, anything else at Low.
Presets leave motion blur, render scale, anti-aliasing and upscaled textures alone.

## Anti-aliasing and upscaling

`taa.rs`, `taa.wgsl`, `renderer/motion.rs`. One sample a pixel; the projection is jittered and resolved over time. The
rules (clip box, parallax share, uncovered scenery, glass mask) stand in the shader.

- The motion pass draws only what moves of itself, with `Equal` depth: z 1 for moving, 2 for the car. Everything else
  takes the camera's motion from the depth.
- A blended draw that writes depth belongs in the motion pass: gauge markings and grilles are such draws, and without
  their motion the glass mask takes them new each frame.
- Glass over the car gathers as the rest; the mask takes a frame new only where the stage is behind the glass.
- Each frame's resampling of the history blurs what moves, whatever the kernel: a half-pixel shift passes nothing at the
  Nyquist frequency. So the new frame's share rises with speed.
- Below 100 % the resolve reconstructs at the output's size (after Qualcomm's Snapdragon GSR 2, BSD-3), and textures are
  biased by `log2(scale)`.
- A screenshot draws one or two frames and shows nothing of this. Compare the last frame of `--sequence 32
  --sequence-step 12`. `RBR_TAA_DEBUG=depth` shows what counts as uncovered.

## Screen-space reflections

`ssr.wgsl`, `reflection_composite.wgsl`, `renderer/reflection.rs`, `renderer/depth_pyramid.rs`; after AMD FidelityFX
SSSR, ideas only. Wet roads, open water and, from the bonnet and bumper, the car's paint trace rays; the cube and the
sky answer where a ray finds nothing.

- A ray is a visible-normal GGX sample (Heitz 2018) of the surface's cone, walked through a nearest-depth pyramid from
  coarse to fine. A ray behind something skips cells, doubling. `Reflections::rays` gives rays and cells by quality.
- The paint does not trace in the cockpit: parts of the dash face outside the interior's geometry and gave purple noise.
- Nothing is traced when nothing reflecting is in view. At `off` wet roads and water take the cube and sky alone.
- Above 1440 rows Ultra splits the work: surfaces at full size, rays at half size, then a resolve that rebuilds each
  pixel's hit along its own normal, so that ripples stay crisp. The user chose it for everyone.
- The rays take the relief tile's height and not its slope: bent, they scatter and cost more for the same picture.

## Stage

`stage/`, `visibility.rs`, `renderer/meshes.rs`, `renderer/occlusion_cull.rs`.

What the files hold and what is drawn:

- Geometry `(1,0)`: slots 0 and 5 to 8, mip bias and culling as stored (`DrawState`). The shadow light maps
  (`shadow_0.dat`) are not read: the renderer lights the stage itself.
- Levels of detail (chunk 0x6c): list 1 within 600 m, list 3 beyond 550 m, list 2 always. That is the original's high
  renderer; a reference install often runs low's 200 m.
- Visibility cells `(2,10)` with our reach of 3 km. A converted stage's mesh whose range goes further has no cell: its
  range alone culls it, or a far mountain ends as a cliff.
- Object lanes `(1,1)`, interactive props `(1,6)` at their placement while their cell shows, moved by their solid's pose
  once woken. Water `(1,8)` is our surface. Reflection items `(1,7)` are read and not drawn.
- The sky faces `(1,3)` are the backdrop, and there are two kinds: low baked terrain (retail, most community stages) and
  upright photo panorama strips with an alpha sky and white vertex colour (about one community folder in six; 462, 138
  to 140, 149, 166 to 169, 436). Backdrop code may not take it as flat, facing up or reaching the horizon; the eye can
  see over a strip's top. Check a change on 41M, 462M and 138M.
- `Superbowl_Scale` scales the backdrop's depth in the air's haze (0.2 in 383 of the 387 retail sections). The cloud
  faces (`Clouds.lbs`) and the sky dome (`skyboxes.lbs`) are not drawn.
- Variants of a stage share geometry; they differ in sky, vertex light, light maps and section. No stage paints shadows
  into its track textures.
- Retail textures stop at 4 mip levels; the chain is completed at load. Some community backdrops have a broken last mip,
  which our detail factor divides by: `repair_mip_tail` rebuilds it.
- Community collision labels are unreliable (surface id 254, a road held as grass), so the film and the relief go by a
  texture's majority over its road triangles.
- What lies more than 50 km from the origin is garbage and left out of every box (`coords::STAGE_LIMIT`): 325 to 328
  hold boxes about `f32::MAX`, Inland Road II a vertex 19,000 km off.
- A texture that does not load: a draw's first texture draws white, a cut-out or blended draw is not drawn, a second
  texture adds nothing.
- BTB stages: [btb.md](btb.md#drawing). Their layered, sheen, measured and instanced materials are there.

Drawing:

- `Renderer::record` joins draws of one state into a multi-draw. Order inside a state is not kept, so of two coplanar
  opaque surfaces on a converted stage either may win.
- `renderer/mesh_grid.rs` finds meshes by 128 m cells for the views, the sun's maps and the bakes.
- A mesh whose bounding sphere spans less than a pixel is not drawn (`MIN_PIXELS`): the view has no far plane, so size
  is its reach.
- The occlusion cull is exact: after the prepass a farthest-depth pyramid is built, and a draw whose box lies wholly
  behind it gets no instances. The sky, the backdrop, the car, interactive props, the GPU grass and meshes without
  bounds are never tested. `RBR_OCCLUSION=off` must give the same bytes; `=stats` prints counts.
- Groups of 16 or more placements of one model split into 32 m squares with their own boxes; the bands still switch by
  the 128 m cell, so the picture does not change.

The near ground:

- `terrain_detail`: the window of the draw's own texture with the most detail, tiled mirrored and triplanar, adds its
  high pass. The window must lie on what the near ground shows of the texture: a retail atlas also holds signs and
  houses, and the sharpest part of it drew start signs over the road.
- `relief`: Poly Haven displacement tiles (CC0, `assets/relief/CREDITS.md`) light and shift the near road by its
  collision surface and grade. The relief bends the sun's and lamps' light only; for the sky's light the gaps get
  darker. Damp and standing water lie over it. `RERBR_RELIEF=show` paints each material's share.
- `terrain_bank`: past about 50 degrees the stored texture is stretched along the fall line, so the base colour is its
  mean over a wide footprint with the window's structure on top. It is weighted by the texture's bank share (steep faces
  that lean); vertical faces of a facade keep their texture.

### Plants

`foliage.rs`, `sun_cut.rs`.

- A plant is a connected piece of a cut-out draw. Fences, pylons, signs and people are told from it by the texture's
  name, and in an object atlas by what the piece's part of the texture shows (`foliage::Marks`). The answer is cached on
  disk.
- A crown is a piece taller than grass, shaded as a round body with sunlight falling off through it. Grass takes the
  ground's light.
- Most cut-outs are DXT3 or DXT5 with a smooth alpha. Retail DXT1 cut-outs hold black in their clear texels.
- The sun's maps cut plants at an alpha level finer than the footprint, or crowns fill up and shade like walls.

### Grass

`grass.rs`, `grass/`, `grass_made.wgsl`. Cards are made on the GPU from 8 m tiles (64 x 64 cells) baked on the CPU as
the camera moves.

- Grass stands in a 40 m band about the driveline, on the ground's own texture where the vegetation detector sees green
  within a 0.6 m patch, weighted by the class's prior. A converted Assetto Corsa stage's GrassFX pieces (`[ReRbrGrass]`)
  decide for themselves.
- Cards keep their size with distance and are thinned by rank and dither.
- It casts no shadow, is not in the motion pass and not in the mirrors.
- A screenshot waits for its tiles (`wait_for_grass`), most of a first shot's time at a new place. `RERBR_GRASS_STATS`
  prints what the bake did.

## Air, sky and clouds

`atmosphere.rs`, `air.rs`, `skylight.rs`, `skylight/`, `height_fog.rs`, `sky_lut.wgsl`, `volumetrics/`,
`cloud_volume.wgsl`. The sky is a physical one: transmittance, multiple scattering, sky view and aerial tables (after
Hillaire 2020), which run at every height of the sun, so twilight is the day's path.

Who decides the air:

| Input | From | Sets |
| --- | --- | --- |
| Weather row | launcher, championship, `--sky`, else the stage's season row | visibility (`atmosphere::Look`), cloud cover, the air of hazy, overcast, rain and snow rows |
| The place's climate | `relight::climate`: the retail map number, else the stage's country | the clear day's air (`skylight::Climate`) |
| The author | RSF section, BTB scene, `[ReRbrAir]` | the sun, the time, north, the share of dawn and dusk mist, the grade |
| Not read | `UseFog`, `FogEnd`, fog colours, backdrop range, light, cloud face | |

- The keys of `[ReRbrAir]` in a stage's `settings.ini` are in [btb.md](btb.md). Write `north=0, 0, 1` with spaces: BTB
  reads `0,0,1` as decimal commas.
- `sky_tint` takes the sky's light on the stage toward its grey, for bakes that already carry their own ambient (DiRT
  Rally's).
- The clear reaches are fitted so that fog mixed in linear light veils dark ground as the display mix they were set in
  (`scripts/air-fit.py`, `skylight/fit.rs`; suns at 60 and 35 degrees). The best scale falls with the sun's height, so a
  golden hour keeps more veil.
- There is one medium. The fog volume's air is the aerial table's own, or the height fog's where that is thicker: a
  maximum, not a sum. Past the volume's 800 m the analytic fog goes on from there. Reflected views take the analytic fog
  alone.
- `--fog off|light|heavy`, `--clouds` and `--precipitation` put any sky over any row.

The fog volume (`volumetrics/`): a froxel per 12 x 12 pixels (24 x 24 at `Detail::Low`), 64 exponential slices from 0.5
to 800 m, jittered and reprojected, lit once by the sun through the cascades and the clouds' shadow, the sky, and the
lamps. Each pixel marches it to its depth.

- Nothing nearer than 3 m marches, so the cabin holds no fog.
- Lamps light the air only while no sun does. Headlights reach 40 m into it; tail lamps light none, or they bloom red
  over the night sky.
- The frame is fogged before metering, so the exposure sees the fog. The glass mask keeps the added fog off what stands
  before it.
- Sky pixels beside the stage march to the nearest depth about them, or far twigs stay unfogged black specks.
- Wheel dust is in the volume as at most 2048 drifting blobs. Dust and lamps are a second half of the lit map: sky
  pixels take only that half, the sky holds its own haze.

Clouds (`renderer/cloud_volume.rs`, `cloud_volume.wgsl`): one panorama marched once and again after 1 km across, 100 m
up or a change of light. The clouds stand still: user decision, and a moving sky would cost a march. Their shadow map
covers 8 km. `examples/cloud_survey.rs` measures a sky's cover: partly 47 to 51 %, broken 70 to 81 %, heavy 95 to 97 %.
An overcast sky is the CIE overcast sky with a quarter of the clear sky's light on level ground (Kasten and Czeplak
1980).

The backdrop: drawn after the stage at its own depth, moved out along the eye's ray (1.3 times its distance for upright
faces, 3 times for terrain), so that the stage's far trees stay before it. Its sun lookups sit 80 m higher and its
casters 200 m lower: the stage's edge does not shade it, it casts nothing on the ground it lies over, and far ridges
still shade both. Where the eye sees over a photo strip's top, the sky takes the horizon's light there.

## Time of day and night

`relight.rs`, `sunlit.rs`, `night.wgsl`, `lamps.wgsl`, `stage_lamps.rs`, `lamp_bounce.rs`.

- Every stage is relit (`--no-relight` keeps the bake, for debugging). A stage's vertex light gives only its hue. The
  light is ours: sun through the cascades, the sky weighted by the ambient occlusion computed at load
  (`sky_occlusion.rs`), one bounce (`bounce.rs`).
- The sky's occlusion at a pixel is the darker of the baked one and the screen's. A product darkens twice.
- The hour comes from `--clock`, else `--sun`, else a time word in the section's `Comment` or the folder's name
  (`TimeWord::parse`), else the bake's own hour. The viewer prints which. The start board gets the same hour.
- The bake's sun is fitted from the vertex light (`relight::own_sun`). Under a correlation of 0.35 the author's stated
  sun wins. A stage that states its north has the bake's compass from that.
- The sun does not move during a stage.
- Below 7 degrees under the horizon the night effects come in: stars, lamp shadows, moonlight. The moon is the real one
  for the rally's date in 2004 (`relight::lunar`): arctic 0.35 of full, Mont Blanc 0.07, USA 0.78; the British,
  Australian and Japanese nights are moonless.
- Lamps light in lux. The headlight's beam follows the ECE patterns: dipped cuts off 0.7 degrees down and reaches about
  60 m, main adds an axis lobe and reaches about 130 m. A lamp's patch on a bank is some 20 lux against 0.1 to 0.3 of
  moonlight, 6 to 7 stops, more than one exposure shows.
- The white balance adapts the eye toward the open ground's light by CIECAM02's degree of adaptation, and only partly
  toward a warm one, so a low sun stays warm. The price is a blue shade.
- Stage lamps are found from the alpha of light sprites (`stage_lamps.rs`, `examples/stage_lamps.rs`): no file states
  them. `RERBR_NO_LAMP_BOUNCE=1` takes the lamps' bounce off.

### Moments

`--sun best|golden|midday|dusk|night` (`relight::Moment`; the launcher's default is best; `--clock` wins). Midday, dusk
and night are where the sun stands. Best and golden are found on the stage: rays from driveline points every 10 m, 1 m
up, give the share of the road in the sun for each hour. Best is the sun between 10 and 45 degrees that reaches the most
road, golden the lowest between 6 and 20 degrees that reaches 40 % of it (or 80 % of the most any reaches). A placed
model is one entry in the rays' grid and one tree of boxes for all its placements: a stage can hold a billion placed
triangles, so nothing in a load may take room per placed triangle. A replay keeps the word and solves it again.

### The sun's shadows

`sun.rs`, `sun.wgsl`, `renderer/shadows.rs`.

- Cascades near the car, a far layer redrawn when the eye has moved 50 m, and one world layer drawn when the light
  changes. The first cascade is drawn every frame, the second every other. The third has a turn every fourth and takes
  it only when a moving caster touches it or its slice has left it; its still casters are kept apart.
- The same layers cast for the moon. The headlights have a layer of their own, so lamps cast at dusk beside the sun.
- The car has its own map, with a depth range per 4 x 4 texels to skip the filter where nothing varies. Only the parts a
  view shows cast.
- The light of the ground about the car (its contact shadow and sky) comes from one 256 x 256 map of the 16 m around it,
  instead of a loop in every pixel (`renderer/car_ground.rs`).

## Exposure and colour

`post.rs`, `post.wgsl`, `renderer/road_meter.rs`. The scene is linear light in cd/m2 over a pre-exposure.

- Driving cameras meter one view of the road, 75 degrees across from the unadjusted seat, drawn without the car; in the
  cockpit it is seen through the windscreen's glass. Other cameras meter their own screen. One exposure holds for cabin
  and outside: user decision.
- The meter reads the ground with the sky at a quarter weight. A sunlit scene is exposed 0.9 stops darker, times its
  sunlit share; overcast and snow have their own offsets.
- Local exposure works on the broad light: by day 0.8 of what lies over 2.5 stops above the key goes, and 0.7 of what
  lies under 3 stops below it comes back, at most 3 stops. At night it starts at 1 stop and gives nothing back.
- The clouds are drawn before the road meter reads the scene, else a screenshot in a cloud's shadow keeps the sun's
  exposure.
- The tone curve is Uchimura's (2017), its parameters fitted to 32 photographs of rally and forest roads
  (`~/rerbr-dev/references/photos`, whole and lower-frame L* percentiles). Above the knee a colour keeps its hue and
  gives up chroma (`--tone hue`; `channel` is the plain curve on each channel).
- `--hdr` works on macOS (extended range). On Windows and Linux it asks for an HDR10 or scRGB surface, and only with
  `RERBR_HDR=1`. wgpu has no call for HDR metadata. DX12 offers PQ with Windows' HDR switched off, so the display is
  asked too (`hdr_output::choose`).
- `albedo_remap` (`albedo.wgsl`): the stage textures' grass (0.12 to 0.13), dirt (0.18) and snow (0.77) are kept;
  neutral grey road and rock are 2 to 3 times brighter than the real ones and are lowered (`examples/albedo_survey.rs`).
  The real ranges it aims at were never checked against a source.

What the light must match (sources in `~/rerbr-dev/references/light`: USNO Circular 171, Krochmann 1974, Darula and
Kittler 2002, White 2017):

| Quantity | Published | Ours (`viewer --light`) |
| --- | --- | --- |
| Direct sun at 13 and 51 degrees | 51 to 54, 101 klx | 64.6, 106 klx |
| Clear sky on open ground at 13 degrees | 4.5 to 8.5 klx | 5.4 klx |
| Clear sky at 28 to 51 degrees | 7.3 to 15 klx | 8.0 to 9.9 klx |
| Overcast sky | 9 to 16.6 klx | 7.8 to 12.5 klx |
| Road through the windscreen by day | 400 to 2000 cd/m2 | 300 to 1500 cd/m2 |
| Dash top by day | 100 to 400 cd/m2 | 17 to 240 cd/m2 |
| Cabin roof lining, by day | under 100 cd/m2 | 0.1 to 15 cd/m2 |

### Colour chart

`viewer --chart camera|up` (`grade_chart.rs`) puts a ColorChecker Classic at its published albedos 3 m ahead, lit as the
crowd is, and `scripts/grade-chart.py` reads the screenshot's `.chart.json`: grey card, cast, contrast and saturation at
the same grey. Outside views only: in the car the lit draws take the cabin's light. `scripts/tone-stats.py` and
`scripts/tone-sweep.py` read whole frames against the photographs.

- Against the photographs the frames' shadows and highlights match. The mid-tones' chroma is lower, most of all at
  golden hour, where the shade's grey card reads b* -24 to -31.
- A camera exposes a clear noon 1.5 to 3 stops over the sunny 16 rule (the photographs' EXIF), so a bright grey card in
  open sun is no fault.

## Car

`car/`. A car is `Cars/Cars.ini`, the `.sgc`, `<car>.ini`, `<car>_shaders.ini`, `<car>_settings.ini` and its textures.

- State follows `SShaderMaterial::SetupRenderState`; order wheels, opaque, transparent. An opacity channel means blend,
  alpha test `> 0`, no depth write. `CarPlastic` writes depth and is two-sided. `CarIntGlass` is two-sided, and opaque
  without an opacity channel (the 911 GT3 RS's inner door panels).
- Never drawn: `ghost_*`, `texture_*`, `Plane_*`, `k_*`, `d_*`, switched parts not in their state, wheels of a tyre
  class not fitted, and `pc_e_premove`: its classifier returns kind 10, which no draw list takes (0x1001e59d,
  0x1001e61e), and community models give it a 2.3 m white cube.
- The interior set draws only in the cockpit; the bonnet view draws the exterior.
- A set that lacks a part takes the other set's (`car::share_parts`), so our cars' models hold body and cabin once. An
  older ReRBR draws such a model without them: its pack needs `min_rerbr`.
- The steering wheel is every mesh under the node `i_steeringwheel`, not the meshes about it: rim and column are often
  one mesh with its centre off the hub.
- Converted cars: a `[<material>_bump_bitmap]` section gives a normal map, whose diffuse alpha is the gloss. Finishes
  from DiRT Rally's shaders (`interior.fx`, `interior_flock.fx`, `interior_carbon.fx`, `car_basic`,
  `carpaint_metallic.fx`) are in `finish.wgsl`.
- A class's constants come from `<car>_shader_settings_clear.ini` (`car/shading.rs`). `c41`, `c67`, `c68` and `c90` of
  the game's shaders are unproven.
- Paint and glass are a clear coat over linear albedo. They mirror the surroundings cube in outside views, and probes
  made at load where presets switch the cube off. The probes hold no sun, stars or moon. The game's Ka, Kd, Fresnel
  limits and `LIGHT_SCALE` are not used: they put the car at a fifth of the stage's light.
- Neutral glass, user decision: a window's tint neither darkens nor colours the view; only what is printed on the glass
  shows. A window's blended faces are its pane whatever their class. From inside, glass mirrors nothing: the ray goes
  back into the cabin, which hides the outside.
- Body dirt goes by the car's shape (`car_dirt.wgsl`): arches, sills, behind each axle and the tail most. No car's
  `Dirt` or `TireDirt` map is read: they cover 1 to 30 % of the body, and 36 of 114 cars have an empty one.
- Contact shadow is our soft one, always. The game's `car_dpshad2.tga` is not read.

Where the body and wheels go (`playback/frames.rs`):

- The body stands at the physics' own height, the model's origin at `-vecCenterOfGravity` as in the original
  (`CCar::Vf28x`). Our own cars' physics origin is on the ground (`Race::model_origin`). A recording has no root, so its
  body goes to the mean of its wheels.
- Each wheel stands at its tyre centre's height. Across and along the car it sits at its model node and moves by its
  physics centre's motion: NGP's rest centres lie up to 14 cm in half-track and 11 cm in wheelbase from the models'
  nodes.
- 10 of 108 installed models stack all tarmac wheels at one node (Fiesta Rally2, i20 R5 and WRC, DS3 WRC, Polo WRC and
  others), the i20 WRC 2020 swaps two gravel names, the 911 GT3 RS its front and back. `car/wheels.rs` finds the first
  class whose four nodes are apart and matches by nearness.
- Brake discs move with their wheel without its roll. Suspension links stay with the body: the game's linkage is not
  ported.

### Tyres

`car/tyre/`. The car draws the wheel set of the fitted tyre's class, the tarmac one where a model lacks the class, and
on it rubber made for the tyre's kind. The models cannot show the kind: their tread is a texture on a cylinder, without
a normal map.

- The cut (`shell.rs`): triangles joined through welded points fall into parts; the carcass is the part that reaches the
  radius, spans the width and stays clear of the hub. A tyre welded to its rim is cut at the lip where the face under it
  shows as a rim. A wheel that fails keeps the model's tyre on all four. 91 to 97 of 102 RSF cars take made tyres, by
  class.
- Kept are dark rims welded to the tyre (the i20s, Fiesta Rally2 and WRC 2019, the quattros, 911 SC RS, Celica TA64,
  Leon): the cut cannot tell rim from rubber.
- The treads are drawn after rally tyres of each kind (Pirelli's catalogue pictures), generic, with `RERBR` on the wall.
- `--tyre N` fits a kind, `--tyres model` keeps the model's rubber; the viewer prints which it took and why.

### Cabin bake

`car/cabin/`, `cabin.wgsl`. At load rays from points 2 cm apart on the cabin's surfaces give the sky seen through the
windows and three bounces, spread 5 cm along the surface, plus one shadow ray to each lit dial. A frame reads one value
a vertex and weighs it by the sky and sun of the moment.

- Cabin textures are painted dark for a game without this light: they work as albedos of 0.002 to 0.04. Each texture's
  median face is lifted to a dark plastic's 0.04 (`bake::albedo_lift`).
- The lamps' bounce in the cabin is taken 40 times (`CABIN_LAMP_LIGHT`). That is not energy-honest: the honest value is
  invisible.
- BC7 textures must be decoded for the bake, or their albedo counts as white.
- Tried against flat dark plastics and dropped: a normal from the texel's brightness (nothing at a slope of 3, wet
  blotches at 8), a grain bump (not seen under TAA), a reflection on the dials' glass (a grey veil), an albedo floor
  (the i20's flocked dash loses its texture), the near occlusion at twice its weight (recessed faces black), and the
  original textures in place of the upscaled ones (grainier, no less flat).
- `--debug-view cabin-light`, `cabin-albedo` and the other `cabin-*` views show the terms.

## Lights

`lights.rs`, `lamps.wgsl`, `lamp_bounce.rs`. The game: `CCarLightSystem` (`CCar+0x838`) emits `CSigCarLight` per lamp;
`CHH_World::OnCarLight` 0x10068e30 swaps the `Predicate = on/off` parts.

| Kind | Lamps | Switch box | On when |
| --- | --- | --- | --- |
| 1 | headlights | `light_lf/rf` | always (its setter is never called); ours: the headlight key |
| 3 | tail | `light_lb/rb` | always |
| 4 | brake | `brake_lb/rb/m` | brake to the drive `> 0.1` (0x4f1e40), pedal swap included |
| 5 | reverse | `reverse_lb/rb` | gear index 0 (0x4f1ed0) |

- A lamp is lit by its kind's switch, the master word `+0xdc` and its works bit. The `lightglass_*` part goes with the
  glass bit.
- `<car>_settings.ini` `LightN`, key `kind * 4 + i` (0x10016fd0, 0x100158b0). Only the first record of a key with a
  `Switch = true` part switches.
- No flare sprite is drawn, user decision: some sit off their lamps.
- Damage: the light block (handler `+0x3b24`) holds each kind's group at `+0x1c + 0x20 * (k - 1)`, lamp `i`'s works and
  glass at `+8i` and `+8i + 4`. Kind 1 is the differential's pair `+0x3b40` (0x4ecc30), 3 the steering's `+0x3b80`
  (0x4ecd30), 4 the suspension's `+0x3ba0` (0x4eccb0), 5 the hub's `+0x3bc0` (0x4ecdb0), 2 and 6 the driveshaft's and
  brake disc's (0x4ecbb0, 0x4ece30). The master falls in `EngineGate` 0x4ef680 and returns with the service repair; no
  repair restores a pair; `Reset` 0x4f19b0 sets every word to 1.
- A recording holds neither the drive's gear nor the lamp block: both live on the heap outside the recorded car. A
  playback shows no reverse and no broken lamp unless its events file has them.

Ours:

- A lamp shows as its lit part at its real luminance: the kind's intensity over the part's area. Tail and brake parts
  glow in the lamp's red, whatever their texture. Only `CarLight`, `CarGlass` and `CarPlastic` faces of a mixed part
  glow.
- A lit part follows its lamp by switch box, else by its name (`e_light_lf_lit`), else by the nearest `Point_light_*`.
  Names go first: a tail part's middle can lie nearest the reverse point.
- A lamp with no lit part (the game shows its flare alone) lights the lens faces about its point (`lights::bare`,
  `lens_of`).
- A tail record that faces forward is an always-on headlight. The Escort Cosworth's and 306 Maxi's lamps are such
  records.
- `e_brakedisc_*_lit` is a hot disc and not a lamp.
- Headlamps by the car's year: halogen before 1998 or without a year, xenon from 1998, LED from 2010
  (`Headlamp::of_year`). A spec's stated lamps (`lights` in `car.json`) replace the guess.
- At night, or with `--light-pod on`, the car loads with its light options merged in (`rsf::night_options`), the first
  by folder name where variants tie. A car with neither record nor point takes them from its "on" option.
- The lamps' light off the ground: the CPU integrates the beams over the road into four patches ahead and one behind
  (`lamp_bounce.rs`), and faces above the ground take them.
- `examples/lamp_survey.rs` lists what lights on each installed car.

## Damage visuals

`damage.rs`, `damage_parts.rs`, `crack_decal.rs`, `dirt.rs`. Inputs: CAR1's zones and PEV1's `CSigCarDamage`, or
`--damage` and `--crack` by hand.

- Deformation is the original's bit for bit (`tests/damage_data.rs`): per subtype-3 panel over the 64 zone lists,
  normals kept, the scrape in the vertex alpha. Interior panels without a morph follow their exterior twin.
- Cracks: code 3 is the front window, code 4 a side window or, at index 4, both rear halves; slots hold 2, 1, 1, 1, 1,
  2. The crack's picture is ours, at `WS_Broken.dds`'s star positions.
- A detached part moves rigidly by its `DET1` body: the game's own motion after `OnDetachFromParent` is untraced. A door
  turns on its hinge by the angle `DOR1` carries (`coords::door_swing`); the pivots lie at every retail car's front
  outer door edge.
- Dirt: each tyre payload adds `mass * 1e-5`, capped at 0.9. Ours weighs water 0.3 and dry tarmac 0.01, or a car fills
  up on clean tarmac within two minutes.

## Water

`stage/water.rs`, `water.wgsl`, `ssr.wgsl`. What lies on the road comes from the water map ([water.md](water.md)):
puddles, and the wetness of tarmac. Rivers and pools have a surface of their own.

- Loose road takes its film by the collision ground; its water sits in the gaps of the relief.
- The river's slope map is generated, at three scales, moved by the stage's own scroll averaged over coincident
  vertices, or a triangle's seams show. The wave spectrum, speed cap, drift, shelter and colours are guesses.
- Ripples and screen reflections fade from 12 to 30 m a pixel (a guess); past that the water mirrors sky and banks.
- Water triangles are grouped by 8 m cells. With no reflecting patch in view the whole reflection pass is skipped.

## Particles

`particles/`, `effects/`, `particle_target.rs`, `rain.wgsl`. Everything thrown is ours and built in (`builtin.rs`):
nothing reads `PS_*.ini`, `particles.dat`, `particletextures.ini` or `Tracks.ini`'s `Particles`. The aim is a good look;
there is no comparison with 1.02.

Inputs:

- The tyre payload is the game's (`E82F_BlkD0::Emit` 0x5ddba0 emits `rate * frame dt`; layout in
  `rbr_recording::particles`). Its contact edges are 0.20 m apart, its velocity `+0x50` is not the patch's, its splash
  `+0x98` is 0 in every drive.
- Rubber is 0 to 1 in the game's payloads and a slip speed in m/s in those a playback builds from poses. So the spray
  takes the slip of a live payload from its mass flow (`particles::slip_of_mass`).
- The emitters' "camera speed modulation" (`+0x180`) scales the car's horizontal velocity, not the camera's
  (`CamHandler` 0x5d8600, `GenVel` 0x5d91fb).

How it runs:

- The CPU keeps the pools, the emitters and every random draw; the GPU moves, sorts and draws (`particles/compute.rs`,
  after Thomas, GDC 2014). A pool is a ring: a birth takes the oldest slot when it is full. There is no collision with
  the depth buffer.
- The pass is bound by fill: a dusty chase covers the screen hundreds of times over. On frames of 1800 rows or more the
  mist and the soft particles are drawn at half size into a target of light and transmittance and laid over by depth.
- In the cockpit a mask in the car's frame keeps spray out of the cabin (`particles::cabin::CabinMask`), not a sphere
  about the eye, or the spray outside the doors goes too.

What is thrown (`particles/wheel_spray/`):

- By surface, wetness, slip, speed and standing water. Dust takes the mean colour of the stage's own loose road within 3
  m of the driveline, green left out; neutral where little of the road is loose.
- A puff takes the sun averaged over its depth, so that tree shadows print as shafts, and fades over its back half and
  over level ground, so that no sprite cuts a line in the road.
- Front tyres throw a plume from standing water past 0.15 (`BOW_WATER`) and splats onto the glass. Water entry sheets,
  snow clumps, wind-blown snow, their rates, speeds, sizes and spin are guesses.
- Stones are not thrown and impacts raise no dust puffs: user decisions.

## Windscreen and wipers

`glass/`; `glass/model.rs` documents the chart, the inputs and the wipers' schedule (1.3823 and 1.3195 rad, 0.4 s each
way).

- The windscreen's fine water is a GPU simulation (`sim.rs`, `sim.wgsl`): 65536 beads, substeps of 1/120 s, a grid of
  1.5 mm cells to find what touches, merging by volume in integers so that order does not matter. The larger drops and
  the ribbons run on the CPU. Side windows have a film of beads that is not simulated.
- After a seek a frame can hold 1100 substeps. They go in submissions of 120: in one they pass amdgpu's 2 s ring timeout
  and the GPU resets.
- A drop's pin goes as `16 (2 mm / r)^2` m/s2: its edge holds by its width while the pull moves its mass. Drops from
  about 4 mm run on a windscreen, from 2.5 mm on a side window. They feel gravity less the car's smoothed acceleration,
  and the airflow.
- A wiper turns about its node where that lies within 12 cm of one of its ends (all 438 interior wipers of the retail
  and RSF cars), else about the end that two of three signs tell: lower, thicker, off the rubber's line. The lower end
  alone takes the tip on 46 of them.
- The pane's own light (dust, specks, scratches, dried spots) is held against the view behind it, or a low sun turns the
  glass white. Its strengths are tuned against onboard footage: clear away from the sun, hazy toward it, a few faint
  streaks.
- What the glass lets through at each cell comes from the window part's texture, so a printed sun strip takes no dust
  and hides mud.
- The panes' cells are placed corner by corner in stage space: offsets turned on their own leave cracks some kilometres
  from the origin.
- Cars without `i_window_f` (the M3 E30) have no windscreen water.

## Tyre marks

`tyre_marks.rs`, `skidmarks_pass.rs`. Ours; 1.02's skid marks are not drawn.

- Width 0.21 m on loose ground and snow, 0.235 m on tarmac. A section every metre, 800 m a wheel, faded 90 to 220 m from
  the eye. Tarmac takes marks only from sliding.
- Snow walls: `Snowwall_Bottom` (0x58) is the road's edge, 0.6 to 9 % of the wheel tracks on the retail snow stages'
  driving lines and 25 to 39 % at 2 m beside them.
- A seek replays only 4 s, so captures show short trails.

## Ghost, fences and dials

- `ghost.rs`: the ghost's mesh, look, pose and placement. `--best-ghost` is ours. RSF's `.gch` files are not read: user
  decision.
- `fences/`: `.fnc` lines are `CFenceHandler` cloth, pushed by the car's `c_e_body`. The textures are generated to the
  retail tiles' measured layout. Fence meshes are kept out of the plant finder.
- Object-lane wire fences (`decals::blend_objects`): a mesh texture such as stage 81's `FENCEBIG_TILE` passes the 60/255
  cut at 25 % of its texels at 128 x 128, at none at 16 x 16, and is a uniform 51 at 8 x 8. Upright wire that the cut
  would lose blends instead. Its footprint and transition are guesses.
- `dials/`: a community car's needles and displays from RBRHUD's gauges, drawn into the dial textures. `needles.rs`
  turns a model's needle meshes about the pivots its gauges file gives.
- `X_glow.dds` beside a car texture is its emissive mask, lit with the dials.

## Characters

`characters/`. The game: `.lbs` `(2,14)` items in `(2,15)` random groups, Lua 4.0 scripts, `.sga` clips, the exe's LCG
and msvcr71's `rand()` (`--seed`).

- Our people stand where the author put people: an item whose model is a person (`load::person`: `spectator`, `media`,
  `marshal`, `male*`), after its group and load script pick it as the game does. No retail person model, clip or texture
  is read, and no person's script runs. Animals, birds and props stay retail.
- An item lies up to 0.46 m off the collision ground and is snapped to it. The `*_flip.sgs` models face the other way:
  241 of 242 near the road face away from it at the item's turn, 1254 of 1279 others toward it.
- A stage without placed people (BTB, the rally school, 1.02's track 4 and 68 to 89) has no crowd. A stage can list its
  own in `people.ini` ([btb.md](btb.md)).
- The figures are Microsoft Rocketbox avatars (MIT, `assets/crowd/CREDITS.md`), built by `scripts/crowd/build.sh`. Clips
  are kept once a sex: every figure has the same skeleton. Snow stages cast only those dressed for it. They wear no
  hats: fitted beanies looked like bowls.
- They are skinned on the CPU, because the motion pass takes given vertices. Near ones every frame, those past 50 m one
  frame in four, none past 250 m. `RERBR_CROWD_DUMP=1` prints the cost.

### In-car crew

`characters/incar.rs`, `alive.rs`, `crew.rs`, `assets/crew/` (`scripts/crew/build.sh`). Two figures built in, for every
car.

- They sit at `D_driver_use` and `D_codriver_use`, hips 18.5 cm above the node, which puts the helmet at 1.02's head
  height. A seat node turned back by 2 degrees or more leans its figure (`recline`, [cars.md](../docs/cars.md)); no
  installed car's node turns more than 0.6.
- The driver's hands hold the car's own rim, measured from the `i_steeringwheel` mesh: the node can lie 5 cm off it. The
  arms are two-bone IK. Gear and handbrake moves go to `D_hand R_gear` and `R_handbrake` with 1.02's ring of moves.
- What they do of themselves is a plain function of the drive's frames, so a replay repeats it.
- The cockpit draws the driver's arms and the whole co-driver, never the driver's head: the eye is in it. Crew baked
  into an interior set (`i_drivers`) is not drawn (`car::BAKED_CREW`).

### Recovery

`recovery/`. On the outside assistance's call the picture fades out, the physics places the car in the dark, and our
people put it back on its wheels or push it, seen by a bystander's camera. The picture is back in the player's view at
3.95 s, before the controls at 4 s.

- Presentation only: the physics' car stands at its place throughout. The scene is planned once from the time of the
  call, so a replay or seek shows the same one.
- No scene where nobody can hold the car, where four wheels find no ground, or on ground steeper than 20 degrees.
- `viewer --recovery-at STEP,left|right|stuck` plays it anywhere in a drive.

## Rescue helicopter

`rescue/`. Our model (EC135 by Proxecto cREAgal, CC BY-NC-SA 4.0, `assets/helicopter/CREDITS.md`,
`scripts/helicopter-convert.py`) and flight in place of the retail scripts, on every stage. It comes on the flow's
retire codes 1 and 2, on key K, or with `--rescue-at STEP`.

- `site::plan` looks for a landing place in rings of 20 to 90 m from the collision and the drawn solid faces: the retail
  `.col` covers only the road's edge. Tiers: clear ground, the road, else 35 m ahead. Touchdown at 19.5 s, the retail
  script's 19.6.

## Mirrors

`mirrors/`, `renderer/mirrors.rs`, `mirrors.wgsl`. `--mirrors on|off`; `--reflection-rate` and `--reflection-res` set
how often and how sharp.

- A pane is found in the interior set (`Mounts`): mirror parts, or the opaque glass-class faces of retail cars, welded
  and flat, seen from the eye and sending its line back along the car. The largest by its faces' area wins, one a side
  and one in the middle; by its box the rim about a glass can win. `examples/mirror_survey.rs` lists what each installed
  car has.
- A mirror is set as its driver would set it (`Glass::aim`), not as the model's pane lies: of 235 installed door mirrors
  52 showed only the car as modelled and 98 looked over 15 degrees outward.
- Its image is at most 1024 x 512, with the stage to 300 m and without particles or grass. Each mirror is drawn from the
  view that shows most of its glass.

## Triple screens

`triple.rs`, `renderer/views.rs`, `bin/viewer/triple.rs`; for players [screens.md](../docs/screens.md).

- The cameras' field of view is the centre screen's. The sides follow by their angle and frames, each off axis.
- A view keeps its own temporal state, parked while another draws. The first view, the centre, draws what they share:
  the cascades fitted to every view, the cube, mirrors, grass, the motion's meshes. The exposure follows the centre.
- Without `--triple-monitors` one window holds the three in thirds; with it each monitor has a window, and a frame
  acquires all three or draws none. `--video` stays single.

## Curved panels

`curved.rs`, `curved.wgsl`, `triple::Curved`. The whole panel's angle is the cameras' field of view. One flat view
covers it and the last pass maps each window pixel onto the cylinder, so temporal state, glare and exposure run once.
HUD and menus go in after the warp, at most 16:9 wide in the middle. A flat view per strip of the panel showed lines and
steps of glare where strips met.

## Live frame loop

`bin/viewer/window.rs`, `window/feed.rs`, `live/mod.rs`, `playback/lead.rs`. Each frame, in this order:

1. Acquire the surface's texture (`desired_maximum_frame_latency` 2). This is where the loop waits.
2. Read the input thread's last poll, for the menus, the flags and the gear.
3. `Live::pump`: take the answers that came, without waiting. The car is drawn at the newest step (`playback/lead.rs`).
4. Build, encode, submit, present.

- The live process steps on its own clock. The input thread polls the devices every 1 ms and sends it each change, so the
  car's input does not wait for a frame. (In RSF, NGP's thread polls every 1.1 ms, and a change reaches the car's control
  in 1.0 ms at the median.) The picture is a render frame behind.
- The pacer (`bin/viewer/pacer.rs`) delays a frame's start when the GPU is the limit, and on Wayland paces to the
  refresh. Under sway, mailbox and immediate alternate short and long frames; fifo is even.
- `RBR_LATENCY=script` flips the steering every 500 ms and prints the time to each stage of the frame at exit; `frames`
  prints each frame.
- `--video FILE` renders a replay offline with its sound; `--video-span FROM,TO` only those seconds. Spans repeat to the
  byte only with `--anti-aliasing off --no-particles` and no grass.

## Screenshot server

`viewer STAGE --serve SOCKET [--headless] [--watch]` keeps a stage loaded and takes JSON lines; the commands are in
`bin/viewer/serve/mod.rs`.

- A shot starts every frame state again and lets it settle, or two shots of one place differ by the jitter's phase and
  the exposure.
- The probes bake at the start view, so a shot differs a little from a one-shot `--screenshot` of the same camera.
- `reload` costs a whole load. Headless it drops the old stage first; in a window both are in memory.
- `--edit` shows a placed model in the next shot, only with `--props-index`.

## Upscaled textures

`upscale.rs`, `upscale/need.rs`, `bin/texture-pack.rs`. An optional download makes car and stage textures 4 times larger
at load and keeps them by the source file's SHA-256.

- The model is Real-ESRGAN General WDN v3 (BSD-3). Of ten tried it draws lettering crispest and is three times as fast
  as UltraSharp and Nomos8kSC. The anime and digital-art models flatten grain, x4plus invents letters. All garble
  non-Latin text and small labels.
- A stage's textures are upscaled only where the road sees them magnified, those that gain most for their memory first
  (`stage_plan`).
- The cache never drops a file by age: user decision.

## Measuring

One machine, both builds, several runs, medians. A GPU runs in more than one clock state from run to run, every pass up
to 1.85 times longer in the slow one, and interleaving does not cancel it. Compare runs of one state: on an RX 9060 XT
the fog volume takes 0.12 ms in the fast one.

| Question | How |
| --- | --- |
| Which pass costs what | `viewer ... --screenshot X.png --frames 120 --profile`: a steady state on one built frame. Each frame is read back, so clocks drop and times are up to twice the live ones. For before and after only |
| Steady offscreen times | `--frames 600 --perf-log DIR` |
| A drive's spikes and its CPU | `--replay DRIVE.rrp --video OUT --video-span FROM,TO --perf-log DIR` |
| A live drive | the launcher's Performance log, or `--perf-log DIR` (`perf_log.rs` documents the files); the summary counts from the go |
| The worst case live | `scripts/bench.py` |
| Apple GPUs | `scripts/perf-gpu.py`: `--profile` cannot time passes on tile GPUs |
| Input latency | `RBR_LATENCY=script` |
| Did the picture change | `scripts/render-shots.py` (reference shots, `data/shots.json`), `scripts/light-sheet.py` (hours and weathers), `--serve` with `time` for many cameras of one stage |
| Is the light right | `viewer --light` writes a screenshot's scene in cd/m2 (`.light.pfm`) and its exposure, sun and sky (`.light.json`) |
| Are the colours right | `--chart`, `scripts/grade-chart.py`, `scripts/tone-stats.py`, `scripts/tone-sweep.py` |

- The same build against itself differs in under 0.01 % of the pixels, some by up to 50 of 255 (shadows, particles).
  Judge by means and shares.
- Captures that compare frames draw a few first (`--frames 3`).
- Two machines differ by 2 to 3 of 255 on the same build. Compare on one.
- Runs with TAA judge moving things on `--sequence`, never on a single shot.
- Switches for comparing, read from the environment: `RBR_SUN_AT=elevation,compass` sets the sun of a stage that states
  its north, `RBR_METER_EV` fixes the exposure, `RERBR_NO_TERRAIN_DETAIL` leaves the near ground's detail out,
  `RBR_PROFILE=wait|stamps` picks how passes are timed, `RBR_PARTICLES_TIMING` and `RBR_BTB_STATS` print counts, and
  `RBR_BTB_INSTANCE=off|asked|auto` sets which models of a converted stage are drawn as instances.

### Benchmark

`scripts/bench.py` drives Gabiria (450) in heavy rain at 10:00 from the Fiat 131's cockpit with every option at its
most. Of eight scenes and six cars tried it costs the GPU most; Helette (580) in rain costs the CPU more. It needs a
display that is on: without one the window has no size, or never draws.

### Where a frame goes

- At 4K the scene is bound by pixels: foliage and grass most, then opaque ground. Its fragment shaders hold 72 to 84
  registers on RADV. The post pass and the resolve go by the output's size, not the render scale.
- The sun's cascades do not shrink with the frame. They go by the plants' triangles and by the map: 4096 to 2048 texels
  takes them from 8.3 to 3.3 ms on Ouninpohja (RX 9060 XT). On an M3 Pro a smaller map saves 0.4 to 1.9 ms.
- An installed car holds 29,000 to 708,000 triangles (`impreza95`, Clio Rally3), and each is drawn in both of the car's
  shadow layers, the prepass, the scene and the motion pass.
- On the CPU a frame is mostly the scene's update and its encoding. wgpu's encoding does not get faster over threads.
  Metal has no multi-draw, so its draws are recorded one by one.
- A wet road costs in screen reflections, dense grass in the cascades and the scene, mirrors 0.4 to 1 ms each when
  drawn.

## Decisions

What was chosen, and what was tried and dropped. "User" marks a choice of look that only the user changes.

| Choice | Why, and what was dropped | What would change it |
| --- | --- | --- |
| Our lighting and our particles are the only ones | User. The retail look was a second path through every shader | |
| Clouds stand still, stars are small and few, grass keeps its cards' size and stays out of mirrors, RSF ghosts are not read | User | |
| Highest level-of-detail distances always | The low renderer's 200 m shows the coarse backdrop from a crest | |
| Temporal anti-aliasing, no MSAA | It gathers cut-outs, reflections and shadow noise, and every pass reads one depth. 4x MSAA with alpha to coverage gathers only edges | |
| Our upscaler, not FSR 3 | Even by eye on the car and dash; 0.3 to 0.6 against 0.9 to 1.0 ms at 1080p | Fast edges (wipers, a passing car) judged worse |
| No sharper history filter, no texture bias at 100 % | A sharper cubic draws wavy ridges on gravel. A bias down to -1 changed nothing | |
| Screen reflections split at 4K on Ultra | User. Half size alone loses the ripples, one interleaved ray sparkles, a mirror ray alone looks different, a finest pyramid level of 1 streaks | |
| Reflections by rays on the screen and one cube | Hardware rays for the wet road lacked the instanced meshes and the car, and traced sky and bounce changed a frame by at most 1.6 of 255 against the bake | Instances and the car in the structures |
| Sun cascades drawn in turns | The first every second frame darkens the chase car: its parts shade it a frame late. Longer turns save at most 0.15 ms and let characters' shadows lag | A scrolled map for the still casters (at most 0.3 ms) |
| Fixed alpha cut for plants in the sun's maps | One or two levels finer fill the crowns, a threshold per level opens sparse ones, dither washes the dapple out | |
| Crowns shaded as ellipsoids | Normals per leaf or pixel, turned copies of a card, light through leaves, a tint per tree and dithered crowns were not seen or looked wrong; one volume's normal turns backlit spruces black | |
| No wind in the grass | It has no motion vectors, so the resolve smears it | Motion for GPU-made cards |
| No glints on snow | Crystals of 2 cm show only under a clear sky within 10 to 15 m | |
| Relief from CC0 height tiles | A texture's own brightness as height draws stripes. Poly Haven's photographed surfaces did not look right on every stage. A second layer at three times the size hardly shows. The relief bending the sky's light shows nothing | |
| No single cut for facades | A survey of 20,238 textures over 542 stages finds no clean line between walls, banks and roofs | |
| No far plane | At the game's 10 km the pushed backdrop is cut: 298 of 404 community folders cross it from some point | |
| Fog in one froxel volume, analytic past 800 m | Volume and march cost the same (0.2 to 0.5 ms); the volume pays as one medium for haze, shafts, beams and dust | |
| The fog's sun lobe is fitted, not physical | Henyey-Greenstein at g 0.7 with the sun's full light is 1.6 to 3.4 times brighter toward the sun | |
| No haze that follows the sun's height | The fit that would need it falls from 0.5 at 60 degrees to 0.2 at 5; a golden hour keeps its veil | |
| A partial white balance to a low sun | User. A full one takes the warmth away | A blue golden shade disliked |
| Half of rod vision | User. In full, night ground is violet | |
| One exposure for cabin and outside | User. A cabin exposure of its own, a lift and a taper by the windows were dropped | |
| Road meter for driving cameras | A screen meter swings with the car's paint. A cap at the 97th percentile blacks out what lies beside the beam. Weighting the centre darkens cockpits. A meter of the light on open ground knows nothing of a canopy's shade | |
| Uchimura's curve with held hue | User, from renders beside photographs, over AgX and GT7's curve. The same curve on each channel turns a bright red orange | |
| Glare on all light | Glare only of light past white did not show at 16 times its strength. Karis averaging weakened it and did not reduce flicker | |
| No GGX energy compensation, no area lamps | The car has no rough metal: at most a tenth brighter. Lamps as areas (linearly transformed cosines) turned the wet road white | Rough metal on a car |
| Neutral car glass, no reflection from inside | User. A mirror pass of the cabin cost 1.2 ms for a few levels; a march on the screen cannot see the dash under the glass | |
| No flare sprites, painted light cones or dust from impacts | User. Impact puffs filled the screen for 7 to 25 ms, unseen | |
| Simulated windscreen water, at full size at 4K | User. Cheaper than a film of procedural beads and preferred to it. Half size saved 0.3 ms for softer beads | |
| Tyres made for the kind | Cutting welded tyres by material class lost cars and gained none; by the lip's upper triangles four models lost their rim's edge | |
| Mirrors at 1024 x 512, 300 m | 2048 cost 1 ms, a shorter reach or one-tap shadows saved nothing; blur and FXAA only soften the stairs that jitter removes | |
| Low is our look, cheaper | User. Without the sun's maps everything stands in the sun, and overdraw's shading comes back. Textures at 1024 look soft | |
| Work kept in order on the CPU | A front-to-back prepass, the scene recorded on threads, rayon for characters and parts (worse at the 99th percentile), culling whole cells first and integer sort keys gave nothing | A wgpu whose encoding scales |
| No pipeline cache of our own on disk | A changed shader misses it as it misses the driver's | |
| No reflection of the cabin in the windscreen | User, 2026-12-03. A mirror pass cost about 1.2 ms and was barely seen; a curved-glass trial that marched the depth looked the same | A cheaper pass that shows at a glance |

## Open

Look:

- The far road's glare clips into a low sun (41M at 16:00).
- The mirrors show a sunlit band with straight edges behind the car where the first cascade ends: `sun_point` picks a
  cascade by distance alone. Taking the next one there is untried.
- Golden hour's shade is bluer than in photographs, and the mid-tones' colour is weaker. Only the clean climate's
  aerosol was set against a photograph.
- Cabins are darker than measured ones, roofs and pillars most.
- Relief: shimmer in motion, the tile's repeat, mirrors and cubes were judged in stills only. Pitched roofs keep the
  bank path, not looked at. A stage whose road has no collision label takes no relief (476).
- Nordschleife: broad changes of light on dry ground, cause not found.
- Cut-out backdrop strips keep a faint light fringe (462): their edge texels hold the photograph's sky. Filling the clear
  texels from the kept ones at load changed three pixels a frame.
- A converted Assetto Corsa stage without GrassFX gets poor grass: the detector was fitted on retail ground.
- Stage lamps cast no shadow, and fires (`feu`) give no light.
- Lamps still dark or wrong: pods and bumper lamps drawn in body classes (ADAM R2, 208 R2 and Rally4), points off their
  mesh (Clio Rally3's pods), Fiesta WRC 2014's tails, 911 SC RS's lit parts in `CarPaint`, Escort Mk II's extra
  headlamps, Focus 2006's shared reverse point, cars without a lit tail part.
- Never built: puffs lit from six sides (Unity's VFX Graph documentation) and a wind field that carries the dust
  (Rockenbeck, GDC 2021).
- The windscreen's bead size and rate are tuned by eye; simulated runners leave no wet trail; wiper blades stand 1 to 5
  cm off the glass.
- A tyre has the model's size, not the physics'. A recording holds no tyre. The M3 E30's snow rim shows points over the
  wall.
- Bakes shared under M names (73, 83 to 89) probably fit the wrong hour.
- `CAR_SUN`'s cut in the cockpit's meter may no longer be needed.

Formats and the original:

- Sky dome and cloud inputs (`SkyDome.vso` `c41` to `c66`), the stage's own in-scatter, the stage's `c90`, the car's
  `c41`, `c67`, `c68`, the blend bits of an object's kind byte, reflection items `(1,7)`, `pc_e_window_*` panels.
- `RenderLights`' second visibility test (0x100158b0) and the motion of a part after `OnDetachFromParent`.
- No recorded crash detaches a door by itself, so a hanging and a lost door were only seen by hand. The door's functor
  tables ask for an impact of about 9000; the hardest one recorded gave 8814.

Gaps in what was checked:

- `relight::site` does not know an RSF stage's country in a live run; the climate reads it from the folder.
- Triple and curved screens ran only headless; HDR's tone was not looked at on a display; the dither not on an OLED, on
  curved or triple views or in a video.
- Metal: the upscaler, screen reflections and the occlusion cull have only passed naga's check.
- Frame pacing on niri, Windows and displays over 60 Hz.

Cost:

- Joux Verte's conversion spends 5.6 ms of GPU time at 4K outside every timed span.
- Light grass keeps the buffers of dense grass, 128 MiB.
