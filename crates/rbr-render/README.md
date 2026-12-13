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

- `coords`: axis, depth and colour conventions
- `stage/`: `.lbs` meshes, render states, textures
- `visibility`: visibility cells
- `renderer/`: wgpu passes, pipelines, `Enhance`
- `atmosphere`: a stage's light and haze from its weather row
- `relight`: time of day
- `skylight`, `height_fog`: sky and lighting
- `volumetrics`: volumetric fog, the froxel volume
- `sun`, `foliage`: sun cascades, plants
- `post`: HDR post pass, the composite's sharpening under TAA
- `taa`: temporal anti-aliasing (the default; upscales below 100 % render scale); `renderer/motion`: its motion pass
- `motion_blur`: opt-in motion blur along each pixel's screen motion (`--enhance blur`, with TAA)
- `relief`: the road surfaces' relief tiles (experimental, `RERBR_RELIEF`; `relief` in `terrain_detail.wgsl`)
- `effects`, `puddles`: GPU rain, wet roads
- `car/`: car loading, parts, cabin bake
- `lights`: lamps
- `damage`, `damage_parts`, `crack_decal`, `dirt`: damage visuals
- `particles/`: particles
- `glass/`: windscreen and wipers
- `skidmarks_pass`, `tyre_marks`: our tyre marks
- `grass`: grass field near the road (`--enhance grass`)
- `mirrors`: cockpit mirrors
- `upscale`: textures upscaled at load
- `rescue/`: rescue helicopter
- `ghost`: ghost car
- `characters/`: stage characters, scripted events, crew
- `fences/`: fence cloth
- `dials/`: RBRHUD working dials
- `start_board`: start clock digits and lamps
- `playback/`: recorded drives on the car
- `live/`: live mode
- `camera`, `views`, `game_camera`, `camera_prefs`: cameras
- `stage_probe`: camera `.col` probes
- `hud/`: egui HUD
- `sound`: live sound
- `present`, `profile`: presentation, timing
- `shader_check`: WGSL to SPIR-V test
- `bin/viewer/`, `bin/texture-pack.rs`

Tests in `tests/` need `RBR_DATA` (and `RBR_RECORDINGS`).
