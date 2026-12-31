# rbr-render

wgpu renderer and the driving window. Notes: [renderer](../../notes/renderer.md),
[cameras, HUD, launcher](../../notes/cameras-hud-launcher.md).

```sh
RBR_DATA=... RBR_PATCH=... target/release/viewer track-54_E --car COROLLA \
  --drive $RBR_RECORDINGS/drive-tanner-corolla.bin --enhance all   # play a recording
target/release/viewer --help                                       # every option
scripts/launcher.sh   # live drives: the launcher runs viewer --live rbr-standalone --live --boot ...
```

## src

Each module's head says what it does and why; a shader has the name of the module that draws with it.

The frame:

- `renderer/`: the passes, their pipelines and buffers; `Enhance`, the settings a frame is drawn with; `frame` the
  order of the passes; the reflections, the probes, the mirrors, the clouds, the culling; `offscreen` for screenshots
- `taa`: temporal anti-aliasing and upscaling; `motion_blur`; `post`: metering, glare, tone curve, sharpening
- `stretch`, `triple`, `curved`: a resolution below the window's, three screens, a curved panel
- `present`, `hdr_output`: how a window shows the frame

The stage:

- `stage/`: meshes, render states, textures; `visibility`: visibility cells; `coords`: axes, depth and colour conventions
- `foliage`, `grass`, `terrain_detail`, `relief`, `decals`, `fences/`: plants, the field, near ground, soft decals, cloth
- `puddles`: which ground is the wet road; `water.wgsl` draws the water
- `stage_lamps`, `stage_lamps_pass`: a stage's own lamps and their bulbs; `start_board`: the start clock
- `sky_dome`: painted skies left out; `stage_picture`: a stage's picture
- `stage_probe`, `roadside`, `people`, `verge`: the stage as the cameras and the sound ask for it

Light and air:

- `atmosphere`: light and haze from the weather row; `relight`, `sunlit`: time of day
- `skylight`, `air`, `height_fog`, `volumetrics/`: sky, haze, mist, the froxel volume
- `sun`, `sun_cut`: shadow cascades; `sky_occlusion`, `bounce`: what a vertex sees of the sky and of the lit stage
- `lights`, `lamp_bounce`: the car's lamps

The car and what moves:

- `car/`: loading, parts, tyres, cabin bake; `needles`, `dials/`: gauges
- `damage`, `damage_parts`, `crack_decal`, `dirt`: damage and dirt
- `glass/`: windscreen and wipers; `mirrors/`: cockpit mirrors
- `particles/`, `particle_target`, `effects`: particles, rain and snow
- `skidmarks_pass`, `tyre_marks`: tyre marks
- `characters/`, `rescue/`, `recovery/`, `actors`: people, the helicopter, the outside assistance, all of them together
- `ghost`, `school_demo`: the ghost car, the school's demonstration

The drive:

- `playback/`, `live/`: a recorded drive and a live one on the car
- `camera`, `views`, `game_camera`, `head`, `camera_prefs`: cameras
- `hud/`, `fonts`, `icon`; `sound`: live sound
- `bin/viewer/`: the window, screenshots, video, the screenshot server, the stage editor; `bin/texture-pack.rs`
- `upscale`: textures upscaled at load

Tools: `perf_log`, `profile`, `grade_chart`, `shader_check` (every shader to SPIR-V), `options`, `console`, `parallel`,
`gpu_util`, `uploads`.

`examples/` holds the surveys over the installed stages and cars, and sheets of the HUD. Tests in `tests/` need
`RBR_DATA` (and `RBR_RECORDINGS`).
