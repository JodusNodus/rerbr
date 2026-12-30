# Renderer and visual systems

`crates/rbr-render`: the wgpu renderer, the driving window (`viewer`) and every visual system. Cameras, HUD, live
mode and the launcher: [cameras-hud-launcher.md](cameras-hud-launcher.md); sound: [sound.md](sound.md). Module
map: [crates/rbr-render/README.md](../crates/rbr-render/README.md). Dropped detail (surveys, tuning and timing runs):
rbr-recomp `rust/rbr-render/README.md`, `notes/visual-enhancements.md`.

## Decisions

- Presentation never changes the physics: it reads frames and payloads after a step and writes nothing back.
- Visuals and sound may be better than the original. The base look follows 1.02's data and render states;
  `--enhance` additions are ours.
- Particles aim to look good, not to match 1.02: no bit-exact state, no harness comparison.
- The windscreen gets a modern water-on-glass system in place of 1.02's screen-fixed `NParticleSystem2D` sprites.
- macOS (Metal) and Linux (Vulkan), portable code. `shader_check.rs` validates every WGSL module and override set
  through naga to SPIR-V as wgpu's Vulkan backend does. Reversed-edge `smoothstep` is undefined on Metal.
- The passes make their wgpu objects through `gpu_util` (2026-11-25): full-screen pipelines and passes, 2-D targets,
  the linear clamped and the shadow maps' samplers, buffers, compute pipelines, pipeline layouts, depth states, the
  binding types, bind groups and layouts numbered from 0; a pass that differs (depth, vertex buffers, sparse bindings,
  arrays, mips) keeps the long form around them. 31 files, net -777 lines; the 37
  reference shots byte-identical.
- WGSL the shaders share is a file joined in front of theirs (`concat!(include_str!(..))`): `colour.wgsl` (the
  luminance weights, the plain 2.2 power), `froxels.wgsl` (the fog volume's depth slices), `vertex_words.wgsl` (the
  fields of `Vertex` as words).
- wgpu 30, naga 30, egui 0.37 (2026-10-25, from 27 and 0.33). wgpu 30 checks the fragment stage's sampled textures at
  the pipeline layout (the reflections read 17; `request_gpu` asks the adapter's limit), refuses to reconfigure a
  surface while another thread submits (the loading thread: `present::configure` reports it and the windows try
  again next frame), and reports a hidden macOS window as occluded instead of waiting up to a second for a drawable
  (`present::Acquired::Hidden`: the viewer runs the frame undrawn, the live process stepping, at most every 16 ms).
  egui 0.37 has no default features (`default_fonts` named) and draws glyphs a few levels apart from 0.33.
- Windows ships DXC (`dxcompiler.dll` beside the programs, `scripts/package.sh`): wgpu 30's `Dx12Compiler::Auto`
  loads it and falls back to FXC without it. Under WARP (Windows 11 26100, a VM without a GPU) FXC's shaders crash the
  live drive at its first frame, in `d3d10warp!ShaderJIT::ReadPointerOperand` compiling a pixel shader (3 of 3 runs,
  heap corruption or access violation); with DXC it drives (2026-11-03). Static runs never hit that shader.
- The vertex entry points read `instance_index` themselves and hand it on (`drawn` in `shader.wgsl`). naga 30's HLSL
  adds wgpu's first instance to DX12's `SV_InstanceID`, which starts at 0 in every draw, only where an entry point
  reads it, not in a function it passes the vertex to (`naga::back::FunctionCtx::is_fixed_function_input`). Read in
  `placed`, the car's parts kept in its model space (instance 1, the live drive) stayed at the stage's origin on
  Windows: no body, only the wheels and the seats (2026-11-03).
- Highest quality always: the high renderer's LOD and visibility distances.
- The backdrop `(1,3)` comes in two kinds, and both must look right: low terrain with baked vertex light (retail,
  most community stages) and upright photo panorama strips with alpha sky and white vertex colour (many community stages, 462
  Odry; "Panorama backdrops" below). Backdrop code may not take it as flat, facing up or reaching the horizon: the eye
  can see over a strip's top. Check changes on both (41M and 462M, 138M).
- Output dither (ours, 2026-12-13, proof of concept, `quantised` in `post.wgsl`): the composite adds one step (1/255)
  of interleaved gradient noise, fixed per pixel, to the display-coded colour before the 8-bit write; none on an HDR
  display's float target. Without it a dark smooth gradient bands: 45O chase 23:00, sky crop at levels 10 to 20, equal
  vertical neighbours 58 % and 64 % horizontal, 20 % and 13 % with it (stretched x10 the staircase is gone). Against the
  same commit without it (`light-sheet.py`, 45O chase and 41M, 3 hours each): mean change 0.25 of 255, none over 2; 76 %
  of the chase's pure-black pixels stay black (the rest are floats under half a step, not checked); post pass 0.56 ms
  both (1080p, `--profile`, 2 runs). Reference shots stop being byte-identical (about half the pixels move by one
  level). Not checked: the curved and triple views, video export bitrate, an OLED in the dark.

## Architecture

- Data only through `rbr-formats`. `RBR_DATA` is the retail 1.0 install; `RBR_PATCH` (1.02's `Main_group`)
  overrides it per file (`rbr_formats::data::Data`), e.g. the car's `Fog/` shaders.
- Conventions (`coords.rs`, the one place): stage positions as stored, left-handed, y up, matching wgpu clip space;
  reversed depth (stage positions `@invariant` for the depth prepass on Vulkan); front faces clockwise; vertex colour
  D3DCOLOR (B, G, R, A); no sRGB conversion, non-sRGB 8-bit surface as D3D9.
- Physics is z-up: `stage = (x, z, y)`. The car model's front is `-z`, `+x` its left; `model_to_body` is a mirror so
  model to stage is a proper rotation. A part sits at `F * P * v`: `F` the node's chained world, `P` the 14-word
  transform `T * R1 * R2 * S * R2^-1` (`HH_H7ReadTransform` 0x1000c7a0, `coords::part_to_car`).
- `renderer/`: pipelines per render state, BC uploads, shadows, reflection cubes, the frame's passes (`frame.rs`).
  One sample a pixel: cut-outs (`cutout`) anti-aliased by TAA (below), the alpha test alone with
  `--anti-aliasing off`. 4x MSAA, alpha to coverage and `depth_copy.rs` are gone (2026-10-26); reflections and
  light passes read the single-sample depth directly. `--reflections high|medium|low|off` (`Reflections`, `enhance.rs`; `on` = high); low halves the steps (wet 41M 14.2 to
  12.8 ms, 2.6% of pixels over 8; 45O similar, 2026-10-26). Off: wet roads and water take the cube and sky alone
  (wet 1080p 394M 26.4 to 10.5 ms; 41M similar, 2026-10-25).
  Reflections trace at half size (`reflection_composite.wgsl`): 41M
  chase 12.8 to 6.5 ms (45O similar); thin community-car reflections softer. Additions off: only water differs (44E max 17/255;
  71M 52 pixels over 8) (2026-10-26).
  Rays (2026-11-05, `ssr.wgsl`, `renderer/depth_pyramid.rs`; after AMD FidelityFX SSSR, ideas only): each is a GGX
  visible-normal sample (Heitz 2018) of the surface's cone (alpha `SSR_ALPHA` 0.25 of its roughness times stretch,
  the outer 30% of the lobe left out) traversed through a nearest-depth pyramid (R32F, 9 levels, built each frame by
  compute) coarse to fine, `Reflections::rays` the rays and the cells a ray visits; a ray behind something skips 4
  cells, doubling. Replaced the linear march with a hand-spread cone and its two entry points (one for the additions,
  one without): screen reflections at high, RX 9060 XT, wet 41M 1080p 1.63 to 1.05 ms, 4K 7.7 to 3.97 ms; 45O chase
  0.84 to 0.83 and 3.34 to 3.00 ms; medium and low 0.05 ms slower where little reflects (the pyramid). Dry and fog
  byte-identical; night lamp streaks on wet tarmac a little crisper, lakes' bank reflections fuller; 41M's roadside
  sign reflects shorter and one at the bend not at all (the pixel-exact march stops at the verge grass the linear
  steps stepped over). Not run on Metal (naga's SPIR-V check only).
  GPU occlusion culling of the main view (`renderer::occlusion_cull.rs`, `occlusion_cull.wgsl`; ours, on by default,
  `RBR_OCCLUSION=off` disables it, `=stats` prints the culled counts per frame): right after the prepass (and the
  sun's mask) a farthest-depth pyramid (R32F, 8 levels from half the frame, out-of-frame texels depth 0) is built by
  compute, and a cull pass over the multi-draw arguments recorded after the prepass zeroes the `instance_count` of a
  draw whose mesh box projects inside the frame, in front of the near plane, and wholly behind the farthest depth
  laid over the texels its rectangle spans at 2x2. No box for the sky, sky dome or backdrop, the car's meshes,
  interactive props, the GPU grass, a draw testing no depth, or a mesh with no bounds; instanced meshes carry their
  placements' union box. Exact by construction (a culled draw's fragments all fail against the laid depth): 41M,
  352-Passo Valle, 580-Helette and the AC Joux Verte conversion at 1080p, `RBR_OCCLUSION` off against on, 0 differing
  pixels (AE 0, byte-identical) while 1951 of 2966 draws (844k of 1538k triangles) were culled at Helette and 760 of
  1201 (702k of 853k) at Joux Verte; the scene span there 4.34/3.65 to 3.16/3.20 ms (two `--profile` pairs on the
  fixed cascades base, machine shared with other work). Not run on Metal; the unmasked split is dead code while the sun's mask is
  always on, so only the masked path is exercised.
  Cost at 4K (2026-11-06, RX 9060 XT, offscreen, medians of 3 interleaved; LA wet 127 quattro chase, LAc its cockpit,
  B 450 heavy rain 131 cockpit, dry 21 chase): the composite writes the frame with its reflection in one pass (no copy
  and blend; the glass and effects after it, timed as "particles, glass, rain"), nothing is traced when nothing
  reflecting is in view, the full-size trace is depth-tested, the pyramid's first two levels are one dispatch. Screen
  reflections LA 5.78 to 4.78 ms, LAc 5.14 to 2.58 (+1.57 glass), B 5.90 to 2.76 (+2.40 glass), dry 1.21 to 0.99;
  4K shots RMSE at most 0.00035. Where the full-size trace goes, LA: about 1 ms a pixel whatever the rays (0.76 of it
  `puddled`), 0.7 to 0.8 ms a ray, scene mips 0.33, composite 0.41, pyramid 0.16; the hits' colour fetch is
  negligible. Above 1440 rows Ultra traces split (visual trade, user decision 2026-11-06: for everyone, no setting):
  the reflecting draws write their surface (normal, kind, weight) at full size, the rays go from the 2x2's most
  reflecting pixel at half size, and each pixel takes the hits by depth and by how like its own normal theirs is
  (`NORMAL_MATCH`). Then the resolve (`fs_resolve`) rebuilds the hit at the texels' mean hit distance along the
  mirrored direction of the pixel's own normal and of their mean normal, and adds the frame's brightness difference
  between the two, kept within the texels' range and at least half their reflection: the ripples come back crisp as at
  full size (Luceram RMSE 0.0192, Pengonpohja 0.0134; no specks over 30 frames at 60 fps). Screen reflections LA 2.89
  ms, LAc 1.79, B 1.82; GPU frame LA 19.65 to 17.85. Reading at the pixel's own direction alone was darker and
  patchier (RMSE 0.033); the colour difference unclamped left lone dark, blue and yellow pixels. Tried and dropped:
  half size above 1440 rows (LA 2.29 ms, but the ripple in the car's image gone), persistent ray lanes (slower), a
  central ray plus refine, a 1440p-sized trace (ripples lost), one ray a pixel interleaved (sparkle), a mirror ray
  only (another look), finest pyramid level 1 (-0.2 ms, streaks), a longer skip (no gain), normal matching on puddles
  only (softer puddles).
  The car's glass in the cockpit (2026-11-06, `car_glass` in `renderer/frame.rs`: the car's draws that write no depth,
  the panes and the interior set's sun strip) goes into the frame after the rays are traced, before the composite: the
  depth under it is the stage's, so a ray that met the stage there read the glass's colour (the Lancer's red strip in
  the far puddles, wet 21O). The windscreen's film still sees it; outside the car it stays in the frame (the car's
  image in the road keeps its windows). 21O cockpit 4K: scene 5.74 to 5.19 ms, screen reflections 1.89 to 2.32, GPU
  frame within noise; chase and dry byte-identical.
- `--anti-aliasing taa|off` (`AntiAliasing`, default `Taa`, ours after gp4's `taa.rs`; `4x` parses as `taa`): one
  sample, the main view's projection jittered and resolved into the post pass's scene, sharpened under TAA
  (`taa.rs`, `taa.wgsl`, `post.rs`: Halton 2,3, 8 phases an output pixel, `taa::phases`, 18 at 67 % and 32 at 50 %;
  the reprojection, history, glass mask and reset rules are there).
  Measured 2026-10-26 (RX 9060 XT radv, `--enhance all`, 1440p, Laplacian variance): 4x / TAA / TAA sharpened
  forest chase 251 / 136 / 230, cockpit 174 / 95 / 120 (TAA roughly halves the aliasing, sharpening restores about
  half; dry, wet, rain and night scenes similar). `--anti-aliasing off` frames are byte-identical to before in
  13 scenes. Tried and removed: a negative texture mip bias (0 to -1; 201 to 205, no change).
  Motion (`renderer/motion.rs`, `motion.wgsl`, 2026-11-01, after UE's velocity pass): after the main view's stage pass
  the meshes that move of themselves are drawn again with `Equal` depth into an `Rgba16Float` target: the uv motion
  since the last frame, z 1 for moving, 2 for the car's meshes. The car's model-space parts use its previous body; the
  meshes given in stage space (wheels, steering wheel, wipers, ghost, characters, fences, props) keep their last drawn
  positions per vertex buffer (vertex buffer 1). Every depth-writing draw, blended too: the gauges' markings and the
  M3's grille are blended draws that write depth, and without them the glass mask took them new each frame (fog
  Gabiria M3 cockpit RMSE 698). The resolve takes that motion where z is set, else the camera's from the depth; it
  replaced the car's screen box and the steering wheel's and wipers' rooms (`taa::Room`). The box gave the road under
  the car the car's motion (smeared gravel behind a chase car, 208 Helette); the wheels now carry their roll. 34 stills
  within RMSE 9/65535 of before, `--anti-aliasing off` byte-identical; wipers and wheel as solid as before (GC8 Luceram
  rain, 8-frame sequence). Pass 0.06-0.34 ms, 1080p RX 9060 XT (208 chase the most); TAA as before.
  Upscale (`fs_upscale` in `taa.wgsl`, 2026-11-01, after Qualcomm's Snapdragon GSR 2, BSD-3): below 100 % render scale
  the resolve writes the output's size (history and post pass there) instead of the post pass stretching the frame. Each
  output pixel gathers the 3x3 jittered samples by a Gaussian of their distance in output pixels, at a share of 0.1 over
  the scale per unit of weight (`taa.rs` `KERNEL_AREA`); the clip box is the unweighted 3x3 (weighted by nearness:
  stair-steps, speckled grass); the motion is the 3x3's nearest depth's; where clipped hard or moving fast (3/4 at 32
  output pixels a frame, 64 before 2026-11-05: a chase camera's roadside smudged) the history gives way to a Catmull-Rom of the frame held
  within the 3x3 (the nearest sample drew blocks, a Gaussian smudged). Textures biased `log2(scale)` in the main view
  (`texture_bias` in `shader.wgsl`; Laplacian variance 50 % flyby 122 to 163). Rain and particles go into the frame after
  a copy (`Taa::keep`) and their difference is added, out of the history. The reference shots draw one or two frames, so
  compare 32-frame sequences (`--sequence 32 --sequence-step 12`, last frame). Laplacian variance, 1080p, chase 208 /
  cockpit Fiesta / flyby Clio / rain cockpit GC8: native 572 / 437 / 739 / 1980; old stretch 67 % 112 / 129 / 153 / 608,
  50 % 43 / 71 / 62 / 276; upscale 67 % 442 / 273 / 382 / 1151, 50 % 206 / 206 / 219 / 716; FSR 3 (`render/fsr-motion`,
  RCAS 0.8) 67 % 480 / 268 / 351 / 821, 50 % 311 / 204 / 231 / 571. By eye even with FSR on the car and dash, FSR smoother
  on fast-moving edges (wiper, a passing car's roof). Resolve 0.32-0.59 ms at 1080p (FSR 0.86-1.04, old 0.05-0.09),
  scene 3.2 to 1.8 ms at 50 % (RX 9060 XT radv). 100 % and `--anti-aliasing off` byte-identical to before. Untested on
  Metal.
  Road detail at speed (2026-11-05): each frame's resampling of the history blurs what moves (a half-pixel shift passes
  nothing at Nyquist, whatever the kernel), so the near road lost most of its grain while driving. Measured on 32-frame
  live sequences (75 km/h, step 12 and step 24 for twice the motion; Gabiria tarmac, 532 gravel; road-crop Laplacian
  variance, 1080p, still / moving before / after / TAA off): tarmac chase 747 / 221 / 442 / 1010, gravel chase 1071 / 345
  / 699 / 1514, tarmac cockpit 536 / 337 / 401 / 901, gravel cockpit 475 / 149 / 178 / 900; 67 % cockpit tarmac 244 /
  147 / 235, gravel 174 / 53 / 93. Fix: the new frame's share rises 0.3 by 32 pixels a frame (`fs_taa`, was 0.1 by 16) and
  the upscale's frame alone 3/4 by 32 (was 64); edges (guard rail, fence wire) still smooth, still frames unchanged,
  the 36 reference shots within 0.35/65535 RMSE, no added work. Tried: a sharper history cubic (Keys a = -1.5: wavy
  ridges on gravel; -1: +10-35 %, dropped for the simpler change); a negative mip bias was tried before (above).
  Foliage smear (2026-11-27, user: vegetation trails while driving, gone with `--anti-aliasing off`): `fs_taa`'s clip
  box is the 3x3 (was the cross), both resolves tighten it to 0.6 of `CLIP_SIGMAS` by 8 pixels a frame
  (`clip_sigmas`), and the speed's share rises as the square root of speed / 32 (`moving`). Shader validation only:
  not yet compared by eye or measured.
  Fences and silhouettes (2026-11-29, user: better, fences still smear): `fs_taa` takes the 3x3's nearest depth's
  motion (as `fs_upscale`; the pixel's own gave an edge the background's), both resolves clip within the 3x3's YCoCg
  range as well as the variance box (`clip_range`), and where the 3x3's nearest and farthest points reproject apart
  (parallax: a fence's wire against what is behind it) the new frame's share rises to 0.7 from 0.75 to 4 pixels
  (`parallax_share`; still and turning views keep their history). The grass's wind sway is removed (no motion vectors).
  User drove it; not measured. Next if needed: the car exempt from the parallax rule, depth rejection.
  Uncovered scenery (2026-12-07, user: the roadside smears when turning, Chevron cockpit): scenery coming out from
  behind something nearer (the A-pillar, the cage, the mirror, a trunk) fetched that thing's history, and the colour
  clip let it through as copies of its edge trailing over a hedge. Both resolves now keep each output pixel's distance
  along the view's axis (the 3x3's nearest; `R16Float`, a third target swapped with the history; `Taa.depth` holds the
  depth's terms, `taa::depth_terms`) and take the new frame where the farthest of the four kept about the reprojected
  point falls short of the point's previous distance by 1.1 to 1.3 times the 3x3's own range (`uncovered`,
  `UNCOVERED`; `RBR_TAA_DEBUG=depth` shows it). The user's replay of Chevron (Spa Rally 2026), Fiat 131 cockpit, 4K,
  `--at 30000 --sequence 60 --sequence-step 4`, against `--anti-aliasing off`: the pillar's ghost lines over the hedge
  gone at 100 % and at 67 %, dash and cabin unchanged. Autopilot sequences at twice the motion (1080p, 532 chase, Odry
  chase, Pirttikulma cockpit): Laplacian variance 4 to 14 % up, within 3.6/255 RMSE of before, no new difference from
  the no-AA frames; a side window whose scenery moves more than its width a frame is taken new whole. The chase views
  never showed it (nothing in front of the scenery). Pass time not measured.
  Glass over the car (the dash below the windscreen, the cabin behind the windows, lamp lenses) gathers as the rest:
  the mask takes the frame new only where the stage is behind the glass (2026-10-31). The lower windscreen (alpha about
  0.9 at its grazing angle) was taken new every frame, its dash edges and reflected cabin never smoothed; its
  frame-to-frame change halves (Fiesta Rally3 cockpit), rain drops and wipers as before. All 34 shots change: cockpits'
  lower windscreens, chase views' rear windows and tail lights smoother, the view through them slightly softer.
  Dark specks on the car's silhouette in a still chase view (3 pixels over 20 luma below their neighbours; 34 with
  off) are the thin dark sliver's real coverage, not a history lock: the raw jittered frames alternate dark and
  bright at those pixels.
- Pipelines are specialised by override constants (`pipelines.rs` `PipelineKey`: `LIT`, `INSIDE`, `CABIN_SET`,
  `FRAME_KIND`, `KNOWN`, `DRAW_*`; each carries only the code it runs).
  Dead code still held registers: 200-470 byte spills per thread in the stage and car pipelines on an M1 Pro (Metal System Trace, no Dynamic Caching). Native x 0.75 on the M1 Pro, every enhancement: road and chase
  51-57 to 15-20 ms, cockpit 188 to 20 ms; frames as before within a few edge pixels. Live at 1280x720: 107 to 156
  fps; full-screen cockpit 12 to 54 (2026-10-25). The fog, the sun's cascades and the car's shadow still spill
  (~150-310 bytes) in the stage pipelines.
- Small arrays indexed in loops (`harmonics`, `texel_filter`) are written out: Metal kept them in memory.
- Stage pipelines on threads (`pipelines.rs` `Pool`, `Pipe`): the stage has 15 to 40 pipelines of one big fragment shader, each about
  1 s of the driver's compile, made one after another before (Kaihuavaara all enhancements 35 s, Roure with grass 15 s, empty Mesa
  cache, radv). The load queues each new key to a pool (`RBR_PIPELINE_THREADS`, default 4; 1 = in place) and waits at the end of the
  mesh loop. Kaihuavaara 35 -> 15 s at 4 threads (8 threads 8 to 11 s, 12 threads 8 s, 32 threads 7 s), Roure 15 -> 3.5 s at 8; peak
  memory about 0.35 GB per thread (Kaihuavaara 1.1 GB at 1 thread, 2.2 at 4, 3.3 at 8, 10 at 32); the compile CPU time rises (35 ->
  60 to 80 s) with the threads: contention in the driver. Rendering unchanged (37 shots RMSE 0).
- Tried and dropped: wgpu's pipeline cache kept on disk (Vulkan): a changed shader misses it and the driver's cache alike, so it
  gave nothing after an update (38.1 s with it, 37.2 s without) and only replaced a wiped driver cache.
- Reflections medium, low and off differ from high by up to 35, 58 and 79 in the wet 45_O scene (1280x720, Xsara,
  every enhancement; 2026-10-26, RX 9060 XT, radv).
- Tried and removed (no gain on an RX 9060 XT, 2026-10-26): the car's shadow filter taps (`Quality`, `--shadows`,
  `SHADOW_TAPS`, `CONTACT_TAPS`; medium saved ~0.2 ms but differed from high in the cockpit with sun through the
  windows by mean 0.3-0.7, 1% of pixels over 5-10/255, so the filter stays high's 4 and 6; `--shadows X` and
  `shadows =` were read and ignored, taken out 2026-11-05), the stage's weather in the pipelines (`WEATHER_KNOWN`, `Conditions`), the
  day-only pipelines (`DAY_ONLY`, `night_probes`), the split reflection pipelines (`REFLECT_WATER`; one pipeline
  draws water and wet road, the draw's mode says which).
- Passes over the kept frame draw into it (`Renderer::over_attachment` in `renderer/frame.rs`);
  `viewer track-20_N --anti-aliasing off` failed validation before.
- The car's shadow map's depth range about each 4x4 texel cell (`ShadowRange`, `shadow_range.wgsl`,
  `renderer/shadows.rs`): the cockpit gains little, its own faces vary within the filter.
- The car's shadow layers draw only the parts the view or the outside views show (`GpuMesh::present`, 2026-10-30):
  outside, the hidden interior and the other state of a lamp or window cast no more. 580 208 chase 1080p 1.03 to
  0.71 ms; cockpits byte-identical, outside views within 0.4 % RMSE (shadow edges by a few pixels, the interior
  through the rear window).
- The sky draws after the opaque meshes at depth 0 (`PipelineKey::sky`): the frame matches the sky-first order
  (13 scenes) but for `--anti-aliasing off`, where 10 cut-out edge pixels on track-54_E differ by up to 3/255. 4K
  cockpit on Semetin at dusk in heavy rain, every enhancement: 36.7 to 31.3 ms (M3 Pro, 2026-10-20).
- Run to run (Metal, M-series, 2026-10-20): 18 of 18 runs match (without the depth prepass's `discard`, 66_E's
  spectators and twigs differed in ~1 run in 3). Still open: with 4x MSAA only,
  ground triangle edges differ by up to 35/255 (33_N at 2000, ~half the runs) while uploads, draw lists and matrices
  are bit-identical; from the fourth frame on, 24 of 24 runs match, so captures comparing frames render a few frames
  first (`--frames 3`).
- Inputs: the recording frame and the live records (`rbr_recording` documents the CAR1/PTC1/PEV1/DET1/CLK1
  layouts); playback's `PTC1`/`PEV1` from `RBR_PARTICLE_EVENTS` (`particles/sidecar.rs`), else none.
- Presentation clocks step 7 ms per payload period; a live answer of several periods is one game frame.

## Live frame loop and input latency

`bin/viewer/window.rs`, `live/mod.rs`; measured with `RBR_LATENCY=script` (`bin/viewer/latency.rs`: a ±0.5 steering
flip every 500 ms, ms from the flip being due to each stage, summary at exit; on screen by Wayland's presentation
feedback, or on macOS the Metal drawable's `presentedTime`: wgpu keeps the drawable, so `shown/metal.rs` makes
the layer a run-time subclass of its class whose `nextDrawable` keeps it). Ours, per frame, in this order:

- acquire the surface's texture (the loop's wait: a free image, the refresh under fifo; `desired_maximum_frame_latency`
  2, `window.rs`);
- the gamepads' poll (the pause menu's navigation) and the input thread's last poll (`window/feed.rs`): the input read;
- `Live::pump`: the payloads due at 7 ms per period (at 60 fps 2-3 a frame, all with this read), then up to 6 ms
  waiting for their answers (one frame of 5-6 NGP steps: p50 1.5 ms, p95 2.2 ms with the pipes), so the frame draws
  the step of the input it read;
- the playback shows the newest answer; the crew's wheel and hands take the car's control the last step took (CTL1,
  the filtered value, not the device value);
- CPU build and encode (6-8 ms at 4K cockpit), submit, present; GPU 10 ms (4K, 4x AA, cachy's RTX 2080 Super Max-Q).

cachy, 4K 60 Hz, scripted flip, 3 runs each, p50 (p95) ms from the flip: before, input read 7.5 (16), answer
taken 25 (33-45), submitted 41 (49-62), GPU done 51 (58-71); after: 9 (16), 11 (16-32), 18 (21-49), 28 (30-58).
On screen 41 (46) with direct scan-out, 61 (61) composited; `play.sh` sets `MANGOHUD=0` (it added p95 tail). With
`MANGOHUD=1` (set for every program by the user's `environment.d`) the viewer crashed at every exit after a live drive
(SIGSEGV or `free(): invalid pointer`, 47 cores from 2026-10-31; reproduced 2/2, 0/2 without it): dropping the window's
wgpu instance unloaded the Vulkan loader, the driver and the layers before the process's exit handlers ran. The window
keeps its instance to the end (`window.rs`): 4/4 clean exits (2026-11-03). Shots, videos and headless runs set
`DISABLE_MANGOHUD=1` before the first instance (2026-12-24): their rare `free(): invalid size` at the exit aborted in
MangoHud's own thread (`mangohud-amdgpu`, 0.8.4) in every core dump, the main thread in its exit handlers.

Uploads (2026-11-02, M3 Pro, `scripts/bench.py` fullscreen, GPU-bound at ~51 ms): the large writes (the car's moving
parts, grass, drops, particles, marks, motion, dials; ~6.5 MB in ~37 writes a frame) go through `uploads.rs`
(`StagingBelt`, 4 MB chunks), submitted on their own before the sun's maps, reflection cube and mirrors read them;
`Queue::write_buffer` made a staging buffer a write and filled fresh pages. Hidden and skipped frames submit them
(`Renderer::skip_frame`; unsubmitted writes kept their memory). With the dials below, 3 runs each: render 3.94 to
3.12 ms, scene update 2.19 to 1.62, finish scene commands 1.68 to 1.22; 19.3 to 19.5 fps.

Live (`rbr-standalone --live`, the only live mode; the viewer has no pacing of its own): a frame per physics step on
its own clock (a late wake's frame takes the missed steps, cut at 0.1 s), each with the newest input; the input thread
(`window/feed.rs`) polls the devices every 1 ms (50 ms keepalive, one-shot flags ORed until a frame takes them); an
STP1 record (`rbr_recording::realtime`) after each stepped frame carries force, control and input number.
`--frames-out` logs each
frame's digest; `--frames FILE|-` replays such a log; the tools that step a drive themselves (`Live::lockstep`:
captures, `--screenshot --at`, `rbr-sound`) write one unchecked frame a step (1/720 s under NGP). cachy, 35 s
scripted: flip to first step p50 1.64 (p95 1.84) ms; 720 steps/s, one per frame (3 of 25175 two); wake p50 0.075 ms
late (p99 0.28); on screen 42 (51). Wheel: 526 level changes/s against 43/s paced (RSF about 510). Replays: scripted
17999 of 17999, autopilot 17994 of 17994 frames equal.

RSF (drive2 sessions, RSS1): NGP's input thread polls the wheel every 1.1 ms (POL1), one 1/720 s step per frame at
about 580 fps; a poll change reaches the car's control in p50 1.0 ms (p95 1.6), its step's end in 1.2 (1.7). Ours stays
a 60 Hz render frame behind that for the picture; the input and the force are RSF's in real time.

Video: `viewer --replay DRIVE.rrp --video FILE` (`bin/viewer/video.rs`; `--video-fps`, default 60 at 1920x1080;
ffmpeg `libx264 medium crf 18`, `aac 192k`). A `.webp` path writes an animated WebP (`libwebp_anim`, no sound), and
`--video-span FROM,TO` encodes only those game seconds (no sound; the second before warms TAA and the probes up).
The sound renders offline (`Player::offline`); the window, the video and the screenshot share `draw::take_live`,
`draw::choose_camera` and `draw::draw_world`. Start-orbit frames vary between repeated exports, and so does any span
with TAA or the particles on (PSNR about 49 dB, 2026-12-03); with `--anti-aliasing off --no-particles` and no grass a
span is byte-identical between exports. Kormoran I + Fiesta
Rally3 Evo, 1280x720: 63.9 fps render, replay 16920 of 16920 frames equal, video and audio durations match.

## Triple screens (ours, 2026-11-08)

`viewer --triple DIAGONAL,BEZEL,DISTANCE[,ANGLE]` (inches, mm, cm, degrees or `auto`); geometry `triple.rs`, renderer
`renderer/views.rs`, viewer `bin/viewer/triple.rs`.

- Geometry (`triple::Rig`): three like screens, each side hinged on the centre's outer frame edge and turned in by the
  side angle (auto: facing the eye, `tan(a/2) = (w/2 + bezel) / distance`); its image starts past its own frame. The
  cameras' field of view is the centre screen's (the eye sits at the distance that gives it), the sides follow at their
  angle and frames; `Rig::true_fov` is the seat distance's. Each side view is off axis (`coords::off_axis`);
  `Lens::views` gives left, centre, right.
- Renderer (`Renderer::render_view`, `FrameView`): a view keeps its temporal anti-aliasing, the motion's last view, the
  clouds' march and the screen occlusion's history, parked while another draws; the frame's first view (the centre)
  draws what they share: the sun's cascades fitted to every view's slices, the sun's maps, the reflection cubes, the
  mirrors (each from the view showing most of its glass), the grass, the motion's meshes. Like-sized views share the
  other targets; each view's commands are submitted before the next. The exposure follows the centre (later views ease
  over 0 s).
- Per view on the CPU: particle billboards (`Drawn::view`; `particles::facing` takes out an off-axis view's share along
  its axis); the characters' cells and the fences' frustum test take any view.
- Window: without `--triple-monitors` the window holds the three in thirds (spanned display, or windowed): the post
  pass writes each into its viewport, the window is cleared first, and the HUD, menus and loading screen lay out in
  the centre third (`Overlay::set_region`). `--triple-monitors L,C,R` (winit monitor names) opens a borderless window
  per monitor, the main one on the centre; a frame acquires all three or draws none. `--screenshot` writes the three
  side by side; `--video` stays single.
- Checked 2026-11-08 in a headless sway (`WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=3`): both modes on autopilot
  drives (Gabiria, Fiat 131), three 1280x720 windows at 120 fps; single view against main: 5 of 6 reference shots
  equal, golden-532-fiesta-chase 4 px by 1/255 (the facing). Not on real triple hardware; side windows of another
  size get the centre's frame scaled.

## Curved panels (ours, 2026-12-01)

`viewer --curved DIAGONAL,RADIUS,DISTANCE` (inches, mm, cm; `--screen-aspect W:H` for the panel's physical aspect);

geometry `triple::Curved`, warp `curved` (`curved.wgsl`). User doc `docs/screens.md`.

- Geometry: the whole panel's edge-to-edge angle is the cameras' field of view; one symmetric flat view covers it
  (`Curved::flat_screen`: tx = tan(F/2), ty = (H/2) / edge depth) and the warp pass maps each window pixel onto the
  exact cylinder (P = (R sin φ, y, c + R cos φ), bilinear sample). Pure math in `triple.rs` over plain values
  (f64 inside, so R = 1e9 keeps its millimetres; the shader takes the middle depth for the same reason). Refused when
  the diagonal is half the circle or more. 49" 32:9 1800R at 70 cm: true 88.7° (tests).
- Window and screenshots: the flat view renders once into an offscreen texture (all post effects, TAA, render scale),
  sized for 1:1 at the centre column and clamped to the device's texture limit (`curved::flat_size`, cached, re-made
  only on size change), then warped into the window view or the screenshot target in the renderer's output format.
  HUD, menus and loading screen go after the warp, in the middle at most 16:9 (`triple::hud_region`). Triple screens
  and video export are unchanged (video stays a single view).
- `Lens::fov` has no reader but `Lens::views` and the single view's projection. Scripted lenses (start orbit,
  helicam) and `Orbit::framing` take their angle as the whole panel's too.
- Checked 2026-12-01 (debug builds, headless screenshots, everything `--no-hud`): single view new against main
  bit-identical (3 drive-based reference shots at 1080p: flyby, chase, rain cockpit; one 5120x1440 start view), triple
  screenshots bit-identical (3840x1080). Flat limit (`--curved 49,1000000000,70` vs the single view at the same 50°,
  5120x1440): mean 0.55, RMSE 3.1, max 186 at a hard foliage edge (the flat size ceils up to a pixel: a sub-pixel
  resample scale). Before/after at 5120x1440 (`--curved 49,1800,70`, fov 88.7°): the old joins' 2 px lines read 24.2
  and 7.8 mean step against a 1.1 background at 5120 wide, the warp 2.1 and 1.0 with no spikes. Captures kept out of
  git (`/tmp/curved-warp/` on the dev machine). Not re-run: the bench frame rate; not on a real curved panel.
- The 2026-11-23 per-view measurements that motivated the warp (2 px lines, glare/exposure steps of 1-4/255 at the
  joins) are superseded: the effects now run once over the flat view.

## Screenshot server (ours, `--serve`)

`viewer STAGE --serve SOCKET [--headless] [--watch]` keeps one stage loaded and takes JSON lines on a Unix socket, one reply line each (`{"ok":true,...}` or `{"ok":false,"error":...}`); `bin/viewer/serve.rs`, the window's hook `window/serve.rs`. `--headless`: no window (the GPU alone, `--size` the shot size); without it the normal window runs and the commands go between its frames (a reload blocks the window while it loads, both stages in memory then).
- Commands: `goto {s, side?, height?, yaw?, pitch?}` (the review's driver camera at stage s: 1.2 m up, 2 deg down), `camera {eye, dir, fov?}`, `shot {path, settle?=1, size?}`, `reload`, `load {stage}`, `state` (camera, load ms, RSS and peak MB), `quit`.
- A shot starts every frame state again (`Renderer::restart_frames`: exposure metered outright, TAA jitter, GTAO and blur noise, cascades) and draws `settle` frames before the shot's, as a screenshot's first frame precedes its shot. Without it two shots of one spot differed by 6.8/255 (the jitter phase and the exposure carried over: the post pass eases the exposure by the time step, which is 0 at a fixed time).
- Equivalence with a one-shot `--screenshot` of the same camera (mean abs diff, 1280x720, `--clouds heavy --clock 14:00 --enhance all,grass`): TM piece 0.73 to 0.93/255, retail track-54_E 0.02 to 0.53/255 (the probes bake at the start view, a one-shot's at the shot's).
- `reload` re-runs `scene::load`, the renderer, grass wait, warm-up and probe bake (the same unit as the loading thread) on the kept GPU device; the pipelines are rebuilt (no cache), so a reload costs a load (7.3 s on a 187 MB TM piece against 7.5 s a one-shot), the gain is the shots after it (80 ms to 1.3 s) and one process. Headless drops the old stage first (one in memory).
- `--watch`: a thread polls the stage folder twice a second (file names, sizes, times, the folder's inode) and asks for a reload once it changed and held still for 1.5 s (a whole-folder swap included); the camera is kept.
- Client: `~/rerbr-tracks/night-tools/vctl` (outside the repo).
- Measured 6 Dec (`--clouds heavy --clock 14:00 --enhance all,grass`, 1280x720): load 10 s on a 1 km TM piece, 21 s on
  full Theux; a shot at a place not shot since the load 0.55 s (piece) and 3.2 s (Theux), mostly the grass tiles in
  reach baked for that frame (`wait_for_grass`), at a place shot before 0.08 s (piece) to 0.8 s; RSS held 1.5-1.9 GB
  (peak 2.8) on the piece, 4.5 GB (peak 5.4) on Theux. Shots match `shots.py`'s of the same camera bit for bit.
- With `--edit FILE --props-index FILE` an `edit add` of a `model` prop shows in the very next `shot` (0.2 s); without
  `--props-index` the preview draws nothing (`Library.path` unset).

## Faithful and ours

| System | Faithful | Ours |
| --- | --- | --- |
| Stage | slots, render states, LOD lists, visibility cells, lanes, props | LOD 600 m, texture fallback, water surface |
| Sky | linear fog (particles, backdrop) | the weather's values from its row's words (6e), sky, haze caps, tone curve |
| Car | parts, switch states, classes, draw lists | lighting, reflection cubes, sun and contact shadows |
| Lights | switching, part predicates | headlight key, night light, no flares |
| Damage | deformation, scrape, crack projection, dirt level | crack texture, glass grime, detached motion |
| Particles | emitters, classes, handlers, rain instances | step, pools, lighting, sparks, chimney smoke |
| Glass | wiper angles and timing, bug data | the water-on-glass model |
| Ghost | mesh, look, pose, files | race-time origin, best ghost |
| Characters | placement, Lua, triggers, clips, crew IK | shading, CPU skinning |
| Fences | `CFenceHandler` cloth | inside test, body placement |
| Dials | RBRHUD data | all drawing |

## Stage

- Geometry `(1,0)` slots 0, 5-8, mip bias and culling as stored (the shadow light maps are not read since
  2026-12-03) (`stage/mesh.rs` `DrawState`).
- LOD (chunk 0x6c): list 1 within 600 m, list 3 beyond 550 m, list 2 always (`stage/mesh.rs` `LOD_DISTANCE`;
  reference installs run low's 200 m).
- Visibility cells `(2,10)` (`visibility.rs` `CELL_REACH`/`DRAW_REACH`/`CUBE_REACH`): ours draws to 3 km, so from
  a crest the stage shows rather than the coarse backdrop (61_M from 80 m up: 27k to 70k triangles).
- A BTB mesh whose range reaches past `DRAW_REACH` (`LODOut` over 3 km: a converted stage's far scenery) has no cell
  (`stage/btb.rs`, 2026-11-20): with cell = bounds the cells culled it at 3 km whatever its range, so Joux Verte's
  mountain (3.6 to 3.8 km, `LODOut` 10000) drew cut off as a cliff. Its range alone culls it now; scene 2.04 to
  2.06 ms at the reference shot.
- Size, not distance, is the main view's and the mirrors' reach (ours, 2026-12-14; `MIN_PIXELS` in
  `renderer/frame.rs`): a mesh whose bounding sphere spans under a pixel is not drawn (a 1 m one past about 2 km at
  1080p), since the view has no far plane.
- The backdrop's pieces have no bounds (no reach, no levels); each view culls them by their vertices' box
  (`GpuMesh::backdrop_bounds`, 2026-10-31): 580 chase 2.04M to 1.85M triangles, surroundings cube face 0.51 to
  0.35 ms, frames byte-identical.
- Load (`Renderer::with_progress`): the meshes' drawn vertices (`sun::with_normals`, `foliage::with_plants`, ...) are
  made over the load's threads 1024 meshes at a time, the uploads in order (2026-10-31): 580 renderer creation to the
  sky occlusion bake 5.0 to 4.1 s, byte-identical. The cockpit eye's fit (`views::cockpit_back`, twice a load) casts
  its lines only at the interior triangles whose boxes come within reach of the eye: the 208's car load 1.9 to 1.0 s,
  the 42 community cars' mounts identical. The glass's film samples (`film_corners`, `Tints::film_tints`) go over the
  threads too: `glass::Drawn::load` 0.56 to 0.25 s. The road and ground marks (`Stage::mark_surfaces`) share one load
  of the collision ground and one lookup per ground triangle: 580's stage load 2.99 to 2.14 s. The road's edges
  (`puddles::mark_roads`) map only the film triangles' edges, the others' looked up and the edge distances found over
  the threads: 2.14 to 1.66 s. The grass's ground texels (`grass::add`, decoded and blurred per ground texture) are
  made over the threads before the ground triangles number them: 1.14 to 0.39 s. The bounce bake's surface maps leave
  out the grass's unfilled tile meshes, as the shadow casters do: 580's bounce 1.6 to 0.8 s.
  Both bakes take each map's meshes from the mesh grid, as the sun's maps do (2026-12-30): a 20 km Assetto Corsa Rally
  stage of 118,000 groups bakes its bounce in 3.3 s, was 10.7, frames byte-identical. Its sky occlusion stays at 11 s:
  17 million draws of the nearest levels.
- Garbage geometry (2026-11-04): what lies over 50 km from the origin (`coords::STAGE_LIMIT`, `on_stage`) is left
  out of the world shadow layer's box, the height fog's ground and the sky occlusion's tiles (boxes cut to it).
  SS Ai-Petri and Uchan-Su (325-328) hold 1224 triangles and block boxes about `f32::MAX`: the world layer spread over
  them and lit the stage as at night under a white haze, and the tile grid wrapped and panicked; Inland Road II's
  stray vertex 19 000 km off asked a 342 MB tile buffer. The grass's light readback (`Renderer::grass_light`) reads
  in parts of the device's largest buffer (Aguimes 562: 381 MB over 256).
- Missing textures (2026-11-04, user decision, were magenta): a draw's first texture that did not load draws plain
  (white: the vertex colour), a cut-out or blended draw's not at all, a second texture adds nothing
  (`renderer/textures.rs` `bind_key`). Savopohja's road, Ponteareas' tent, El Fargue's far cards.
- BTB stages (RallySimFans track folders, `stage/btb.rs`, `rbr_btb::scene`, `Lod::Band`): [btb.md](btb.md#drawing). Instanced placements (`ReRbrInstanced`, or 8 or more placements by default): `renderer/placed.rs` (per placed vertex ambient records, crowns), `vs_main_placed`. A group of 16 or more placements of one model, cell and band is split by 32 m squares (`stage::placed::SPLIT`): the views, the sun's maps (sides only), the reflections and the occlusion cull test each square's own box (`GpuMesh::cull_bounds`), the bands still switch by the 128 m cell's box, so the image is unchanged (0 differing pixels at 10 cameras on TM_spa26_chevron, DR2 Spain 02 and Poland 01, 3440x1440 Ultra); GPU frame 0.8-4.6 ms less in Chevron's woods, 0.2-0.8 ms on DR2, CPU unchanged; the tighter occlusion box alone within noise (2026-12-15).
- Object lanes `(1,1)` (`stage::OBJECT_ALPHA_REF`, kind-byte address modes).
- Interactive props `(1,6)` (`stage/mod.rs` `InteractivePose`): every retail record drawn at its placement while its
  cell shows; live moves a woken prop by its solid's pose. The car's glass (no depth write) goes over them.
  Scenery physics: [physics.md](physics.md).
- Sky faces `(1,3)` before the stage; the global cloud faces (`Clouds.lbs`) are not loaded since 2026-12-03 (our
  volumetric clouds; `CloudName` only gives the cover, `Atmosphere::cloud_layer`). Water `(1,8)` is our surface (`water.wgsl`); reflection items `(1,7)`
  withheld; the sky dome (`skyboxes.lbs`) is not drawn.
- Textures: weather/wear fallback as requested (`stage/mod.rs` `Weather::fallbacks`; `tests/stage_data.rs`).
- Texture size: from the first mip that fits the adapter's 2D limit (`renderer/textures.rs` `dds_texture`; stage
  484's backdrop is 16384 x 8192, RX 9060 XT allows 32768; checked capped at 8192, 2026-10-27).
- Ours: ground detail noise, the backdrop's own texture as its detail (`backdrop_detail` in `shader.wgsl`), road
  shine on specular slots 6 and 8 (the game's formula, our `c90`); the wet film is the `wet` addition.
- Ours: the backdrop's texture 0 with a defective mip tail repaired at load (`repair_mip_tail` in `upscale.rs`,
  applied by `repair_sky_tails` in `stage/textures.rs` to the sky layer's `textures[0]` only, 2026-12-08): a 1x1
  whose luminance is under half or over double the plain mean of the level 3 above the last (over 8/255 apart)
  gets its last 3 levels rebuilt as the alpha-weighted box filter of the level above, re-encoded in place; the
  detail factor is clamped to 1.6 (`BACKDROP_DETAIL_MAX`). Evidence: Halenkovice 373's `FARsat.dds` (transparent
  black 1x1, 0.0 to 0.298) read white through the division by the last mip, now shaded hills (chase at 13000,
  RMSE 3123); 11 textures repaired over every RSF stage; 41M and 462M byte-identical.
- Shader hashes (`hash`, `landing_hash` in `shader.wgsl`, `soft_hash` in particles) are Hoskins's "Hash without Sine"
  (2026-11-01). The sine hash's large arguments came out differently on Metal and RADV, so the ground detail's
  patches (up to 22 %) and the exposure after them differed: the same shot at the same commit was mean 13-14 of 255
  apart between the Mac and the desktop, now 2.2-3.2 (Gabiria fly-by, Komarov chase; the rest foliage edges and the
  CPU particles' libm).
- Terrain detail (ours, always on; `terrain_detail.wgsl`, `terrain_detail.rs`, 2026-10-28): the draw's most
  detailed texture window tiled mirrored and triplanar adds its high pass on the near ground (Luceram's 4096
  `z*` atlases, past the upscaler's cap). Load 63-72 ms (52M, 417O); scene pass 1080p 417O rain fly-by 2.74 to 2.84
  ms (golden fly-by, 580 chase and 1440p similar; `RERBR_NO_TERRAIN_DETAIL` A/B). The windows are found over the
  load's threads (2026-10-31): 580's 0.51 s to about 0.05.
  A window lies on what the near ground shows of the texture (2026-12-27, discussion #27; `ground_use`): each part by the
  ground's area it lies on, upright faces (signs, walls) left out, a part under a tenth of the mean cell's area counting
  less (a painted box laid down once, 72 to 86), windows wholly shown first; a texture on upright faces alone has none.
  Before, the sharpest part of a retail atlas won, shown or not: 63 Diamond Creek tiled its start and finish signs
  over the road, 10 to 15 crossed-out leftovers (lines over the snow; 12 dark bands from the atlas's black), 73 a
  house. Search 0.16 s on 580 and 621 (up to 640000 ground triangles on one texture), 15 ms on 63.
- Ground relief (ours, 2026-12-12; `relief` in `terrain_detail.wgsl`, `relief.rs`; `--enhance relief`, in `all`,
  the launcher's "Road surface relief", `road_relief`, on but in the Low preset: user decision 2026-12-13; off
  byte-identical: Pirttikulma night chase against main's build, 532 cockpit): the near road
  lit and shifted by a material tile for its collision surface (`Vertex::wet`: a loose road's 0.5 gravel, tarmac's 1,
  the snow mark snow), at a strength by the surface's grade (`puddles::relief_grains`, a texture's mean over its road
  triangles, `mode.bank.w`: dirt hard 0.3, medium 0.45, soft 0.6; gravel and tarmac fine 0.6, medium 0.8, coarse 1). The switch also marks
  the road surfaces in dry weather (else only with the grass, a sheen or the wet: no mark, no material). Tiles: three
  Poly Haven displacement maps (CC0, `assets/relief/CREDITS.md`, `scripts/gen-relief-materials.py`), 1024 texels over
  2 m (the gravel laid at 1 m and half its depth: a road's stones), the normal and the height in one JPEG, laid flat
  in stage space and mirrored; depths 7.5 mm, 6 mm and 2.5 cm. Under a low sun its light takes 40 % of the lean and
  the shade (`RELIEF_LOW`).
  The normal bends the sun's and the lamps' light only (bent for the sky's, the ground only darkened: 580's banks),
  added to a road's own normal map's (`bumped`; BTB Mattila's near-flat maps); within 10 to 20 m the view's ray is
  followed into the height (8 steps) and 4 steps toward the sun shade it; the gaps 20 % darker than the tops; none
  past 30 to 60 m, none on green ground (`relief_green`). Scene pass 1080p Pirttikulma cockpit 2.21 to 2.31 ms (at
  the first tuning).
  Sweep (2026-12-13; 87 stages: 14 retail, 40 RSF, 26 BTB, 7 AC and DiRT conversions; chase, 17:00, dry, base, relief
  and `RERBR_RELIEF=show` (with the relief on), which paints each material's share): nothing past the painted ground changes (pixels over
  16/255 outside it: 0 to 0.1 %); the painted ground's mean luminance stays within 5 %. Found and fixed: the
  texture's own slopes (the first try's term, brighter as higher) drew stripes across retail Shepherds Shield under
  the lamps and changed ground off the road: removed; gravel 3 cm deep turned BTB Karankamäki's and Kuri Bush 2's
  smooth roads coarse and 11 % darker: 1.5 cm, the shade and the gaps softer; BTB Spa's grass verges are tarmac and
  gravel to the collision: none on green ground (`vegetation`'s test took the sandy gravel roads too: BTB Arula, RSF
  154). RSF 384 Svince's smooth road is `Dirt_Hard_Dry` to the collision and took full gravel:
  the grades' strengths. Left: a stage whose road carries no mark takes none (RSF 476 La Mussara shakedown: its road is `Undefined` or `Grass_Hard_Dry`); pale or straw verges held as
  road keep a share (Spa, Zarubka: nothing seen in the stills); Karankamäki's road the most changed.
  Second sweep (2026-12-13; 14 of those stages at night, from the cockpit, at golden hour and in heavy rain, 5 cockpit
  drives of 10 frames): nothing outside the painted ground changes; rain and night near unchanged (fine structure 1.0
  to 1.25 times the base's). Found and fixed: the golden hour's sun turned Karankamäki's road to cobbles (5.3 times:
  2.5 with `RELIEF_LOW`, the 1 m gravel and the grades); the cockpit's grazing view drew the 2 m gravel as sand
  ripples (Kuri Bush 3.2 to 2.3, Svince 3.0 to 1.5) and the 4 cm snow as crusted ridges (Autiovaara 1.95 to 1.7).
  Frame to frame the road's luminance changes 1.0 (tarmac) to 1.3 (gravel) and 1.6 (snow) times the base's: detail
  moving past, shimmer not told from it. Open: shimmer under the TAA judged by eye in a drive, the tiling's repeat,
  mirrors and the reflection cubes.
  Deep loose layer and water (2026-12-15): each road texture also carries the share of its road triangles whose
  gravel's loose layer is `_Deep` or `_Deeper` (`puddles::relief_grains`, `mode.bank.z` past the ground's 1). From
  40 to 75 % deep the lean takes 40 % more and the gaps 0.3 more darkness (`RELIEF_DEEP`; at 70 % and 0.4 stage 22's
  golden-hour chase was too contrasty, user's call 2026-12-15), so the stones show in the
  shade and under an overcast sky, where the lean alone shows nothing. The grade could not do it: BTB Karankamäki's
  and Kuri Bush 2's smooth roads are `Gravel_Coarse` (29 and 37 % deep; stage 22 79 %, Shepherds Shield 66 %,
  Greenhills 75 and 46 %), and the gaps 0.45 darker on every gravel road drew a pebble mosaic over them (fine
  structure 1.24 to 1.59 times). Tried and dropped: the relief bending the sky's light toward the baked open-sky
  direction (nothing: the direction is near up); a second layer at 3 times the tile's size (little at the chase's
  distance, and a tiling risk). The wet road lies over the relief (`Relief::water`, `puddled`'s `stones`, `STONES_*`
  in `water.wgsl`): damp, a loose road's film sits in the gaps and leaves the tops dry (tarmac's stays even,
  `TARMAC_DAMP`); the water stands to 35 to 65 % of the height by how wet the road is, the tops above it bending the
  normal and reflecting 40 % (tarmac 85 %, bent 40 %: its aggregate drew dark specks and took 5 % off the wet road);
  puddle rims reach into the gaps. The screen-space reflections take the tile's height, not its slope
  (`relief_water`, `under_water` in `ssr.wgsl`): bent, the rays scattered and the pass took 1.2 ms more at 1080p on
  wet stage 22, the reflection looking the same. Relief off: byte-identical (52O and 22O, dry, damp, wet). Against the
  build before, from a free camera 10 m ahead of the start (1280x720, ultra; road region's fine structure), at 70 % and
  0.4: deep gravel dry 1.06 to 1.36 (Greenhills, Shepherds Shield), damp 1.53 to 1.55, wet 1.11 to 1.28 at 1.7 to
  4.7 % darker (at 40 % and 0.3: stage 22's chase 1.21, Greenhills damp 1.33, Shepherds Shield 1.14 to 1.19);
  Karankamäki and Kuri Bush dry 1.00, damp and wet 1.04 to 1.10; tarmac (41M) dry 1.00, damp 1.12 and 1.7 % brighter
  (the aggregate in the sky's sheen, even across the road), wet 1.03. Stage 22's car waiting at the start (TAA
  jitter alone): the road's frame-to-frame change 0.36 to 0.47 of 255, pixels past 4 from 0.69 to 1.04 %, a fine
  speckle near the camera, no crawl. 1080p ultra wet chase: stage 22 scene and screen reflections each 0.1 to 0.3 ms
  more (noisy), 44O the same.
- Damp tarmac (2026-12-15, `TARMAC_DAMP_*` in `water.wgsl`): against four photographs of damp forest roads (the far
  road a silver sheen of the sky, the near road the darkest part), ours was flat from far to near (41M, eye height,
  overcast: 113 to 124 luminance). The film's roughness 0.38 to 0.18 (the sheen; 0.12 would pass the wet road's 0.16
  to 0.29), varied by 0.08 either way in patches of 0.8 and 2.5 m (the gloss only: user's call, no dry-against-wet
  patches; 0.12 broke the sun's streak harder), and the asphalt 0.8 darker again. Gravel and dirt unchanged.
- Steep banks (ours; `terrain_bank`, `bank_low` in `terrain_detail.wgsl`, 2026-10-31): past about 50 degrees
  (`terrain_steep`) the stretched base colour is the textures' mean widened along the footprint's major axis to 256
  texels (`TERRAIN_BANK_WIDE`; the fall-line bands average out, the along-slope patches stay), structured by the
  window's triplanar luma high pass, the paved road kept out (`paved_share`). The footprint there is minified 2 to
  4 times yet streaked, so no magnification gate, and the ground mark covers only half of 135's bank, so no ground
  gate (both tried). Weighted per texture by its bank share (`terrain_detail::bank_shares`, `mode.bank`, 2026-11-01):
  of its steep near-ground faces, how few stand within about 12 degrees of vertical. Ground atlases under 1 %
  (135, Luceram, Sturec), Sardian's facades and Sturec's walls 99 to 100 %: ungated they turned windows plaid and
  stone walls to mush. A uv test (projected from above or not) failed: the banks' uvs follow their faces, the
  streaks are painted in. 135's cockpit bank loses its smears for mottled grass (Clio, 19:30, frame 4900; the gate
  keeps 92 to 100 % of it); scene pass 1080p 3.66 to 3.75 ms there; Sardian byte-identical, banks elsewhere calmer.
  Upright faces (2026-12-13, #17 "vertical textures are not rendered properly"): the window's structure and the one-level
  blur still ran on a facade's or a wall's vertical faces (`steep` 1: Sardian's window bands plaid, its cladding seams
  smeared, dry-stone walls and house walls blurred). `terrain_keep` takes them off where the texture's bank share is
  0: a face within about 6 degrees of vertical keeps none, past 17 all; a bank texture (share 1) and every leaning
  face are untouched. Why not per texture: a survey of 20,238 near-ground textures over 542 stages (RSF and BTB) shows
  no clean cut (buildings 0.3 to 1.0 of their area vertical, gravel and rock banks 0.1 to 0.4, pitched roofs between),
  and ground atlases do hold 3 to 8 % vertical faces. The 49 reference shots against main's build: 30
  byte-identical, 19 differ in small patches (Sardian RMSE 1.3 to 1.5 %, the rest under 0.7 %); diffs and crops of 8
  of them (Sardian x2, 621, Gabiria x2, Semetin, Akina, Joux Verte) show facades, house and stone walls, fences and
  barriers sharper, trunks and ground unchanged; Sardian's facade matches the detail-off render by eye. Pitched
  roofs keep the bank path (share 1 where all their faces lean): not looked at.

## Atmosphere and sky

BTB author domes are install-identical disc-less (audit 2026-12-02: Bareyo's `sky 41M_crisp_clear`
blob grid renders the same with the install; sky-region RMSE 0.26, 0 px > 8 — the blobs are the author's
dome, not a missing-texture gap).

Who decides the air (2026-12-03, branch `render/air-model`; supersedes the author rules in the entries below):

| Input | Source | Sets |
| --- | --- | --- |
| Weather row | launcher, championship, `viewer --sky`, else the season row | visibility (`atmosphere::Look`), cloud cover and face, the air under hazy, overcast, rain and snow rows (`skylight::{HAZY,GREY,WET}_AIR`), the fog's hue (`FOG_HUE`) |
| Place's climate | `relight::climate`: retail map number, else the stage's country (RSF folder, BTB `countrycode`); snow and unknown are clean | the clear day's air: `skylight::Climate` clean 0.05/18.8 km, maritime 0.06/13 km, continental 0.06/14.8 km, arid 0.1/12.2 km (aerosol/reach, the whole air's since 2026-12-23, below; the reaches fitted to the linear mix 2026-12-19; the aerosol of clean from Joux Verte's photo, the rest not photo-calibrated) |
| Author (RSF section, BTB scene) | `with_author`, `with_retail_sun`, `[ReRbrAir]` | sun (`SunDir`, scene sun), time (`Comment`, folder name), north, dawn/dusk `mist` share; grade keys (`sky_tint`, `saturation`, `exposure`, `sun_tint`, `sun_stops`, `grade`) |
| Not read | | `UseFog`, `FogEnd`, `Fog*` colour, backdrop range, light, cloud face; `[ReRbrAir]` `fog_color`, `aerosol`, `reach` (DiRT and AC imports no longer write them) |

The lighting-off linear fog follows the row alone (retail medians under fog rows, the default 259..975 m otherwise).
Captures (`/tmp/air-shots`): Hafren (DiRT's own haze to maritime) RMSE 460 of 65535; Odry on `crisp_clear` (CZ,
continental) 345 (at 0.12 aerosol 1655: the low sun's patches flat, at 0.08 871); Sipirkakim 52 (maritime) 310, far
hills a touch hazier; Ghymno (GR, arid) 205; hazy rows (most retail and DiRT good rows) unchanged by the climate.
Reach (2026-12-03, set through the display mix; the eye-set ones refitted 2026-12-19, below): overcast 15 to 8 to 17.4 km, rain/snow air 4.6 to 2.8 km (light rain's 7 km, stated: not refitted). Visibility is 2.5 times the reach; the clear climates sit at 30-47 km, hazy at 10 km, overcast 43 km.
- Reaches refitted to the linear mix (2026-12-19, `render/linear-stage`, `scripts/air-fit.py`, probe `skylight/fit.rs`): the linear mix `ground * transmittance + in-scatter`
  veils dark ground far more than the display mix the eye-set reaches were set through (grey ground 0.08, sun side, 35 degrees: 300 m +22, 1 km +39 /255 at the same
  density), the frame washed blue (Joux Verte chase, Odry: shaded foliage a blue wall). The scale on the haze's extinction that brings the linear mix nearest the
  display mix at the old reach (grey ground 0.08, a horizontal ray toward and away from the sun, 100 m to 3 km, the tables' own in-scatter; suns of 60 and 35 degrees
  together) divides the old reach: clean 0.41 (7.7 to 18.8 km), maritime 0.46 (6.0 to 13.0), continental 0.44 (6.5 to 14.8), arid 0.45 (5.5 to 12.2), hazy 0.58
  (2.3 to 4.0), overcast 0.46 (8 to 17.4); the mist 0.53 (900 m to 1.7 km), `DAY_HAZE` 0.54 (33 to 61 km), `OUR_NO_FOG` 0.62 (12 to 19.4 km). Not refitted: rows with a stated
  visibility (fogs, rain, snow: `atmosphere::Look`, `WET_AIR`), the aerosol, the hues. The best scale falls with the sun (clean 0.50 at 60 degrees, 0.38 at 35, 0.28 at 20,
  0.22 at 10, 0.20 at 5: the in-scatter toward a low sun is forward Mie scattering, brighter against the ground), so a golden hour keeps more veil than before (decided
  to stay: no sun-dependent veil). Residual rms of the fit at 35 degrees 5/255 (22 unfitted), at 10 degrees 27 (74); dark ground (0.03) still veils more than before at 300 m
  to 1 km (about +12 to +19 /255 at 35 degrees). The photograph of Joux Verte is not on disk and the old numbers are stale (tone and exposure moved).
- The reach is the whole air's (2026-12-23, `render/clear-air-haze`, `skylight::haze_at_eye`). The ground haze alone took it, the aerosol and the air came on top, and by day `DAY_HAZE` past 800 m:
  drawn against stated visibility 24.7 of 47 km clean, 18.9 of 33 maritime, 20.3 of 37 continental, 15 of 30 arid, 19.6 of 43 overcast, 6.1 of 10 hazy. The haze is now what the others leave of the reach (none
  in arid and overcast air, whose aerosol alone gives 30 and 36 km); `DAY_HAZE` is gone, and so is `OUR_NO_FOG` (fog off over a fog row, now the thicker medium: Pengonpohja went hazier). Maritime aerosol scattering 0.14 to 0.07 per km; measured dry medians at European regional sites are mostly under 0.04
  (Pandolfi et al. 2018), about doubled at 85 % humidity (Cabauw 1.9-2.3 in continental air, as Tellus B 66, 22716 lists them; read in a search extract only). The volume lit the table's air with the mist's share and sun lobe (net 0.8 of the table's light at noon); it now takes the
  table's light whole, the mist's share and lobe only over what is thicker than the table's air. Theux 14:00 toward the sun, the air's share of the light at each view's hazier pixels (95th percentile) 0.57-0.80 to
  0.47-0.69, the air's own light there 0.55-0.66 of before.
  What the veil is not: the glare (under 0.2 of 255 on a frame's mean), the volume's lobe adding to the table's (it took light off). What else makes it: the exposure (3220 m, the wood beyond the field, contrast 0.11, 0.17
  with this fix, 0.18 with the old air one stop darker: the raised exposure puts the veiled wood on the curve's shoulder) and the ambient share (`shade_settings`: the stage took 0.5 of an overcast sky's
  light and takes 0.71 of a clear one's, the air all of it; at 1 the overcast Theux views' veil share, 75th percentile, goes 0.26 to 0.13: taken by day under a closed deck, "Shade"). The exposure is a look choice, left open.
- One medium for the clear air (2026-12-19, `render/linear-stage`): the froxel volume's air is the aerial table's own (`skylight::air_extinction`: Rayleigh, aerosol with its absorption and
  haze per km with scale heights, at the eye's altitude; `table_air` in `volume.wgsl`), or the height fog's where that is thicker (a fog row's table haze is its own reach: the max, not a sum,
  keeps one medium), lit with the table's in-scatter along the froxel's ray (the mist's share only where the fog is the air). `air::air` (`CLEAR_AIR` 0.2 and `RAIN_AIR` 0.1 times 1/range,
  eye-set, never fitted) is gone: it had given Pengonpohja's `607O_M_heavyfog_heavycloud` row, fog off, 2.0e-3 /m (1.5 km) on top of the table's haze, and inside 800 m the table's haze
  and that floor both scattered. Where the volume runs (`frame.skylight.x`: the main view's stage and backdrop) `fogged` applies the table's haze only beyond `VOLUME_FAR`
  (the whole path's transmittance over the path to the range, the in-scatter difference over that transmittance, as `height_fog_cover_beyond`). Seam at 800 m (CPU twin of the volume and `fogged`,
  `volume_seam_probe` in `skylight/fit.rs`, clean and hazy air, suns of 60 and 20 degrees, toward and away): 790 to 810 m steps smoothly, the in-scatter 0.2 to 1.8 % under the table's whole path
  (the 64 log slices), the transmittance 0.03 to 0.1 % over. Reference shots (`render-shots.py`, RMSE against main): Pengonpohja 9555 to 3862 of 65535, Odry 4790 to 3819, 532 Fiesta 4854 to 3866,
  Sa Calobra 5489 to 5196, Sipirkakim 3687 to 4219 (a touch hazier far hills), fog rows unchanged (the fog is the air there). Lamps' beams: the clear table's extinction is 3 to 10 times under the old
  floor's, so the beams in clear night air show less than the floor gave (they were already too thin to show, above; the night shots differ 0.002 to 0.005, the snow row's beams the same by eye); no floor
  reintroduced. Decided: the fog's sun lobe stays the display-fitted one (`haze_colour`, `height_fog_light`, the volume's `SUN_SHARE`). The physical one, the normalised Henyey-Greenstein phase (g 0.7) times the
  sun's irradiance, is 1.6 to 3.4 times brighter toward the sun at Luceram's fog (1.6 at 1 degree, 2.2 at 6, 3 at 11; 1.1 times away, `fog_lobe_probe`, `lobe.txt`). The air is the maximum of the fog and the table.
- Clear air in shadow (2026-12-19, `cs_aerial`, `haze_aerial`): within 800 m the volume blends the full and diffuse aerial tables by each froxel's sun visibility through the stage and clouds. Both keep the same transmittance, multiple scattering and moonlight. Bois de Bie 519, golden 12.1° sun, cockpit GC8, 1280×720, no particles or upscaling, `--at-periods 5 --at 7700 --sequence 30`: mean luma in shaded trees (x422–610 y100–285) 177 to 98, sunlit opening (x10–250 y80–270) 216 to 214. Luceram fog and night reference frames identical.
- Volumetric history (2026-12-19, `volumetrics::History`). The previous camera projects world points with its forward matrix. The post pass and full and reduced soft particles read the slot written by the current dispatch. The history test checks reprojection and alternating slots.
- Reflected views take full analytic height fog even within 800 m. With fog off a fog-authored section has its climate's clear air alone, as a clear one (`height_fog::is_volume`; until 2026-12-23 a 19.4 km haze of its own, `OUR_NO_FOG`, over twice the clear air's). Bois de Bie 519M lightfog, fog off, golden GC8 cockpit, 960×540, `--at-periods 5 --at 7700 --sequence 16 --sequence-step 12`, no texture upscaling. In the last frame the luma standard deviation in the trees beyond the fence (x10–151 y100–187) rose from 23.4 to 31.1 levels against 2e0c072ad.
- Daytime fog (2026-12-19, `fog_light.wgsl`): keep the directional sky and fitted lobe by the transmittance of the column toward the sun at the eye. The rest takes the mean sky and ground radiance from the constant harmonic (`cs_light`). This approximates diffuse scattering for the march, far land and sky. Same density, Luceram light fog right bank (1080p x1480–1810 y500–780) luma standard deviation 4.8 to 13.5 of 255, night Luceram unchanged.
Gap: the viewer's `relight::site` still misses an RSF stage's country in live runs (the launcher names the track file);
the climate reads it from the folder.

`atmosphere.rs` takes the weather row's words (`viewer --sky`, the launcher's and the championship's row; without one
the stage's season row by the weather word, `row_name`) and gives them our values (`Atmosphere::of_words`, phase 6e,
2026-12-02): per preset a visibility (meteorological optical range, `Atmosphere::visibility`, which the height fog sees
at its base and the linear fog ends at), per cloud word the cover in oktas/8. Real-world values
(2026-12-02, branch `render/real-weather`, sources in `atmosphere::Look`): light fog 700 m, thick fog 100 m (visibility
code), light rain 7 km, heavy rain 2 km (Koschmieder over rain extinction at FMH-1 rates), light snow 1.5 km, heavy snow
300 m (FMH-1), `nosnow` 10 km; `lightcloud` 0.75 (broken, 6 oktas); the sky's diffuse under cover and the car's sun
shadow from Kasten and Czeplak (`cloud_diffuse` in `skylight.wgsl`, `Atmosphere::sun_shadow`); wet ground albedo 0.65 of
dry while rain falls. The fog colours stay the retail medians (the linear fog of the particles and the backdrop). Before them the medians of the 387
retail sections (images `/tmp/real-weather/`). No
`TrackSettings.ini` is read (the embedded table is gone); the sun is the bake fit's moved by the clock; below r 0.35 the
author's stated sun (`Atmosphere::stated_sun`): a BTB scene's, an RSF section's `SunDir`, or a retail stage's
`SunDir` read from the install's `Maps/TrackSettings.ini` (`with_retail_sun`; the RBR source's content, its only key
read, no embedded table). On the weak fit alone retail 21O (an overcast bake, r 0.31) put the sun behind the start's
left tree line, the road in shade. Retail's per-stage quirks go (a stage's own `UseFog` under a clear row: 5 of 41
`crisp_clear`, 14 of 38 `hazy_partcloud`, 7 of 39 `norain_lightcloud` retail rows). Authors own the place, the
weather row how much weather (`Atmosphere::with_author`, `rsf::settings_section`): an RSF section's `Comment` time
and its `SunDir` where the fit is weak are kept, nothing else (2026-12-03; from 2026-12-02 an author's `FogEnd` was
clamped into the row's band and its fog colour tinted the fog: both dropped). `viewer --fog off|light|heavy` puts our
height fog over any section; `--clouds` and `--precipitation` put any sky over any row. Haze is the linear fog's
range, at least 600 m without `UseFog` (retail 69's light fog, stages 71 and 45's rows at 25..215 m hid the stage in a
white wall; other frames byte-identical, 2026-10-27). The sky gradient, doubled clouds and tone curve are ours.

- One air for every stage (ours, 2026-11-21, `skylight::Air`): under the physically based sky the haze no longer
  takes the section's fog colour, its `FogEnd` on a clear day or the plain word's thicker aerosol. Clear days (any
  section not `hazy`, overcast or raining) take the crisp blue air calibrated on Joux Verte against a photograph
  (aerosol 0.05, hue (0.55, 0.64, 0.80), 18.8 km since 2026-12-19, 7.7 before; `notes/assetto.md`), overcast or rain a grey one (0.1, 4.6 km),
  `hazy` sections a hazy one (0.2, 4.0 km since 2026-12-19, 2.3 before); a fogged section keeps its `FogEnd` as the reach, in a grey hue. A
  converted stage's `[ReRbrAir]` `fog_color` and `aerosol` replace the clear day's only (they overrode every weather);
  the converter no longer writes them. The linear fog and our dawn and dusk mist are unchanged.
- Overcast haze on the stage (ours, 2026-11-27): `fogged` (`shader.wgsl`) took the aerial table only with the sun out
  (`frame.sun.w`), so under an overcast sky the stage and backdrop fell back to the section's linear fog (`FogEnd`,
  855 m on map 41's sections) at 60 % in the horizon's colour: land past about 1 km read near white, whatever the air.
  It now takes the table whenever the sky is on (`cs_aerial` already lit it by the deck). Overcast air is now its own
  (`GREY_AIR`: 0.08, hue (0.64, 0.69, 0.78), 15 km; a deck does not thicken the air), rain and snow keep the old grey
  (`WET_AIR`, 0.1, 4.6 km). `[ReRbrAir]` `reach` (km, `Atmosphere::haze_reach`) sets the reach in any weather but fog.
  Chevron 1.26 km, ridges 3 km off, luma 185 before, 106 after, 100 at `reach=25`, video 92 (the rest is the far
  ground's summer-ortho albedo); vanilla 41O and 21O under `--clouds heavy`: unchanged, far treeline slightly crisper.
- Sky ambient tint (ours, prototype): `[ReRbrAir]` `sky_tint` (`Atmosphere::sky_tint`, 0 to 1, default below) takes the sky's light on the stage (`day_sky` from `day_light`) that far from its luminance in grey to the clear sky's own colour, for bakes that already carry their ambient (DiRT Rally's: the clear sky's blue and the eye balance read as a blue cast in their shade). It rides `SkyUniform.level.z` (as `1 - tint`, guarded so absent is bit-identical); the sky drawn and the sun's light are unchanged. Reference shots (7 of RBR and AC) RMSE 0 against the build before.
- Shade (2026-12-19, `skylight::shade_settings`): sky share rises from 0.5 at sunrise to 0.707 at 8° (half a stop up), under a closed deck to 1 (`OVERCAST_AMBIENT_SHARE`, 2026-12-23, user's call: 0.5 before, while the air scattered all of it, so the veil read twice as strong; Theux and Chevron at 14:00, 8 views: display contrast up 3 to 11 %, frame means down 2 to 6 of 255), stays 0.5 at night. The half share had also read as dusk to `post::daylight` (the day's level 0.73, so 0.44 of the overcast and snow exposures at noon since 2026-12-13); both now hold in full: dry overcast frames 5 to 9 of 255 darker, snow under cloud brighter (lower frame's median L* of 3 views 55 to 72, 95th 69 to 80; the photographs' 66 and 85). Low sun takes up to 30% of the sky tint toward equal-luminance grey, fading out by 30°. Both are look choices, overridden by `viewer --ambient` and stage `sky_tint` respectively. Golden Odry chase luma p5/50/95 40/76/186 to 41/79/183, 532 Fiesta 32/92/219 to 35/95/216.
- Converted stage grade (ours, 2026-11-24, `[ReRbrAir]` `saturation`, `exposure`, `sun_tint`; `Atmosphere::{saturation, exposure, sun_tint}`): `post::conditions` multiplies the weather's exposure and saturation by them (a heavy rain or cloud grade stays under it); `sun_tint` rides `SkyUniform.sun_tint` (`w` 1 when set) and tints `day_light`'s direct light after the balance, only while the sun is up (the moon is not tinted), the sky drawn unchanged. Absent keys leave every path as it was (the branch is skipped). `grade` (`Atmosphere::grade`, `post::Post::new`): the composite samples a 32 x 16 x 16 3D look-up table at its end, on the display-coded colour (the node coordinate is `(c * (n - 1) + 0.5) / n`, trilinear); without the key a 1-texel table is bound and the `GRADE` pipeline override is off, so the composite is built without the sample. The track maker writes these keys from `stage.json options.air` (rerbr-tracks' `notes/track-maker.md`, per-stage grade); TM_chevron fits `saturation=1.3` and a level LUT against the onboard video.
- Converted stage haze (ours, 2026-11-19, superseded in part by the above): `settings.ini` `[ReRbrAir]` (`rbr_btb::track::Air`) gives a BTB stage its own
  ground-haze hue (`fog_color`, display colour) and clear-sky aerosol depth (`aerosol`, `Atmosphere::aerosol`, 0.05
  crisp to 0.2 hazy, as `skylight.rs`' words) and share of the height fog's dawn and dusk mist (`mist`, 0 none to 1,
  `Atmosphere::mist`); without it the section's. AC imports write `mist=0`: at Sa Calobra 06:45 the mist filled the
  valley toward the sun with a beige wash where AC shows the terrain. Sa Calobra at 07:35 with `0.74, 0.68, 0.62` and
  0.3: wall-shot sky (202,208,215) top, (212,214,215) horizon against the AC shot's (187,196,211), (208,208,210), the
  distance warm grey where it was blue (`/tmp/atm/v2`). Aerosol 0.4 whitened 13:00's sky. AC imports write a crisp blue
  haze since 2026-11-20 (`notes/assetto.md`).
- Light-shaft glow (2026-11-19): the glow's 350 m of lit air times its sun lobe made a bright wedge beside Sa Calobra's
  big rock at 07:35, ending in a straight edge where the rock's shadow left the ray (the gate `GLOW_SHADE` saturated
  at a quarter of the ray in shade). Now `GLOW_SHADE` 0.8 (the gate ramps over most of the ray) and `MARCH_GLOW` 0.03:
  the wedge is soft rays. Retail stages: 10O, 54E byte-identical in 18 probe frames; 41M, 54E 13:00 differ by RMSE
  0.0003-0.0019.
- Backdrop `(1,3)` (the superbowl): every item drawn whole with the stage's matrix, its scattering depth by
  `Superbowl_Scale` (`sky_seen`), so the backdrop next to the road stays clear. The frame's linear fog range, the
  camera-anchored frame's flag and the clouds' haze (`SkyboxSaturation`) went with the cloud faces (2026-12-04).
- Backdrop depth (ours, 2026-11-16; `draw_scene`, `BACKDROP_NEAR`, `BACKDROP_BEHIND` in `shader.wgsl`): drawn after
  the opaque stage at its own depth, moved along the eye's ray to at least the game's 315 m and 1.3x its distance
  (upright faces) or 3x (terrain, or no normal); sky domes stay at depth 0. Before, its faces had no depth (the last
  drawn won) and the stage covered it at any distance: at 560O 1.4 km the far tree-line strip painted a grey slab over
  the near one and our 3 km stage's far trees showed through it. 1.3x for all left 560's backdrop terrain over the
  field and 580's teal valley over the far stage. Shots: Gabiria, Sipirkakim, Luceram lose layered pale bands
  (RMSE 0.009-0.024), 580 0.007, 27 of 36 under 0.002 (7 byte-identical).
- No far plane (ours, 2026-12-14, issue 19; `coords::reversed`, infinite reversed depth): the pushed backdrop crossed
  the game's 10 km plane and was cut, wedges or whole ridges (352 Passo Valle: 35 pieces, no normals, so all 3x, at 2.7
  to 5.4 km; 298 of 404 RSF folders have backdrop triangles that cross it from some driveline point). 32 views on 16
  stages: the ridges back (352, 515, 568, 564, 509, 560), nothing else changed (the rest RMSE under 0.0006). Depth 0
  is at infinity (w 0): a ray's direction comes from `camera::ray` (the sun's cascades took NaN from it, black trees),
  the TAA's kept distance is capped at 10 km (`taa::DISTANCE_CAP`).
- Height fog (`height_fog.rs`): the mist at half `FogEnd` (`heavyfog`), three quarters
  (`lightfog`) or all of it at the low ground, thinning with height; the sky to 100 km. Fogged at its own distance,
  as the stage (an earlier 3 km floor left 122 Bruchsal's tree lines as ghosts and its flat backdrop a pale slab from
  above, 2026-10-27); without ground about the eye or at night the linear fog stays, the backdrop at the stage's
  range.
- The sun's light in the air (history: `light_shafts.wgsl`, ours, 2026-10-27, in place of the
  screen-space shafts; deleted 2026-12-02, the volumetric fog below does it now), by day under a sky not overcast: a quarter-size march to the depth, the cascades times the
  volumetric clouds' shadow map, jittered and blurred; negative light, so only shaded air darkens (adding
  in-scatter instead laid a pale veil over the far land). Plus a glow within 350 m, so the sun shines through the
  canopy in rays. Shows in fog and low sun through trees; in clear air faint (13:00 mean under 0.4/255). 0.16-0.18
  ms at 2560x1440 (RX 9060 XT; 0.01-0.14 before). Additions off, overcast, night, night fog and dusk byte-identical
  to before. Tried and dropped: a CPU dust-grid splat for the wheel spray (no visible difference).
  Glow gate fix (2026-11-05): the glow's share in shade (`GLOW_SHADE`) was judged along the ray to the surface only,
  so the shaded air just before a tree's dark side switched the glow on for near trees and off for the gaps open to
  the sky: tree outlines filled with flame-shaped haze, neighbours dark (Falstone II 103O 17:20 light cloud fly-by
  frame 11000; same before the glare and GT7, so since `3c9cad09`). Now judged over the whole 350 m (8 shade-only steps
  past the surface), and past the 150 m cascades the air takes the far layer's shade (was all sunlit). Shots RMSE:
  Falstone 0.043, fog Luceram chase 0.0045, the rest under 0.0025, 20 byte-identical; light shafts 0.11 to 0.18 ms
  at 1080p. Tried and dropped: `GLOW_SHADE` 0.1 (a wash over day Luceram cockpit, RMSE 0.015).
- Volumetric fog, the only fog of our lighting (`crates/rbr-render/src/volumetrics/`, ours; was opt-in
  `--enhance volumetrics`, folded into `lighting` 2026-12-02, with the light shafts' pass, the beams' pass and the
  composite's shafts path deleted; always on since the retail look went, 2026-12-03): one camera-frustum froxel volume
  (~160x90x64 at 1080p, 80x45x64 at `--detail low` (2026-12-16: fog scenes 0.35 ms less on an M3 Pro, RMSE 0.001),
  0.5-800 m exponential slices, jittered, temporally reprojected), lit once per froxel (the
  sun through the cascades times the cloud shadow with an HG lobe, the sky's tables' ambient, the lamps with the
  headlights' shadow map) and composited per pixel by an 8-step march to the frame's depth; the stage keeps the
  analytic fog past 800 m. Replaces the height fog's near part and the light shafts. The height fog feeds the medium, the wheel spray's dry dust a capped world-space trail (2048
  blobs, 12-25 s life, wind drift and settle, mass-conserving dilution as they grow, 4 s fade-in, overlap soft-cap
  0.3 for mutual shadowing, each blob binned into every tile its sphere touches); soft particles sample the volume
  at their depth. The ambient is the horizon's, not the tables' up-irradiance (fitted `HORIZON` 0.04 times the
  fog's `MIST_SKY` share, the sun's lobe dividing the share back out); fog volumes take the horizon's haze read
  back from the sky's tables (`SkyLight::day_horizon`, anti-sun, scaled 0.38 to the analytic veil), night fog
  volumes the dim moonlit up-irradiance. The dust's scatter rides its extinction; the stage lamps light the air at
  a fraction of their track-light (floodlights, not beams); the headlights' beams reach 40 m; the tail lamps light
  no air (even a 12 m halo bloomed red over the night sky). Nothing nearer than 3 m marches (the cabin, with a
  margin past the windscreen: a depth threshold flip-flopped on the pillars and dash). Measured at merge
  (`21b322bb`) the cockpit liner lifted +11 and heavy snow read dark; fixed since (below).
  Fog-open-items (branch `render/fog-open-items`): (1) The analytic fog mixed in display units (`graded(mix(c_disp,
  haze_disp, cover))`); the march added linear scatter over the linear scene, which over dark ground (far forest) was
  about 2x the fog (pow 2.2 is convex). Then the air's froxels held display-unit scatter and `fs_pre_fog` computed
  `pow(pow(scene,1/2.2)*T + air, 2.2) + own`; since 2026-12-18 both are linear (`render/linear-stage`, below): the
  froxels hold linear scatter, `fs_pre_fog` is `scene*T + air + own`; dust and lamps stay a second half of the lit map
  (128 layers, `volume_half`: sky pixels take only that half). With it the slice read is the correct one (`volume_slice` no longer divides by
  `VOLUME_SLICES`, as `particles.wgsl`). Evidence: pian road -9.3 -> +1.3, komarov mid/near +4.4/-5.0 -> -0.5/-0.1
  vs off, with the beams out of the off frame. (2) The marched frame is fogged before metering (`fs_pre_fog`), so
  exposure sees it; the glass alpha (TAA mask) dims the added fog, so the liner stays within 2 of off. (3) Clear air
  is lit with the aerial table's haze colour as `fogged` does, a fog volume with `sky_view` (per froxel). (4) The
  volume's lamps and stage lamps light the air only while the beams' pass would draw (no sun march), else the
  volume added +15 at dusk where off adds +9 (golden-532 windscreen). Pian road's residual +6 is the beams' light
  (`FOG_NO_BEAMS` probe: volume without lamps lands within 0.7 of off without beams). The launcher has no switch
  for it (an old `volumetrics = on` key in launcher-settings is ignored). Night fog (2026-12-02): with the slices read right the headlights lit the volume's air at
  full (no `BEAM_AIR`, no loss on the lamp's path), knee-capped into a flat grey wall over the whole fogged view, cut
  off at the skyline (sky pixels did not march). Now the air's share scatters at `BEAM_AIR` (shared with `fs_beams`
  in `lamps.wgsl`; the dust keeps its whole light), dimmed by `exp(-extinction * d)` from the lamp, and the sky's
  pixels take the lamps' light along 800 m (not the air: the sky holds its haze). Gabiria night chase, heavy fog:
  mean 52 to 40 (off 56, before the merge 31), Sardian 43 to 35 (off 38). Tuning knobs: fog density `height_fog.rs` (`mist`, OUR_* constants); haze colour
  `haze_table`/`haze_aerial` and `MIST_SKY` (`air.rs`); anisotropy `SUN_G`, `SUN_SHARE`, `LAMP_G`
  (`volume.wgsl`); dust `DUST_EXTINCTION` (`volumetrics/mod.rs`) and `dust.rs`; beam strength `BEAM_REACH`.
  Artifact fixes (2026-12-03, `render/volume-artifacts`): (1) a fog volume's haze read the sky table along the raw
  froxel ray, below the horizon the table's ground half: cold blue fog under a hard seam at the horizon (Semetin,
  621 fog); now at `haze_colour`'s elevation (0.02-0.3). (2) The soft particles took the composite's fog back out
  (`volume_lit_rgb`) although over the TAA resolve their alpha is in the glass mask, which already keeps that fog
  off them; with a dense fog behind (transmittance to 0.02) the inverse ran to black and orange blotches (532 dust),
  a glowing rim and a cut at the ground line (Komarov snow). Now over the resolve at the frame's size
  (`effects.volume.y`, `Effects::set_covered`) they fog themselves only; else (no TAA) the inverse stays, clamped to
  black..own colour. Under TAA the half-size target (4K) and the upscaling (`--render-scale` < 1) add their coverage
  to the mask too (2026-12-03, `render/fog-paths-fix`: `fs_composite` blends 1 - transmittance into alpha,
  `fs_upscale` adds the alpha the effects changed, `fs_taa_mist` the mist's): with the inverse, past a dense fog
  behind it the dust vanished, cut along the background's depth edge (Komarov snow plume over the far fog; 4K now
  matches the 1080p TAA shot, 0.75 its mean colour; TAA and no-AA shots byte-identical). Without TAA too (2026-12-03, `render/noaa-fog`): `alpha_writes` keeps
  only the car's blended draws' alpha whatever the anti-aliasing, the main frame clears to alpha 0, the tyre marks
  write no alpha (`ALPHA_BLENDING` put theirs in the mask, also under TAA), `volume_march`
  reads the mask on every path and the inverse (`volume_share`, `Effects::set_covered`) is gone. No-AA Komarov plume
  matches TAA; the glass dims the fog as under TAA (Semetin rear window). Shots vs main (`/tmp/night/noaa-fog`): TAA
  under 1e-5 on 7 shots; no-AA 532 0.020, Semetin 0.017, Komarov 0.010, rest under 0.005. (3) Sky pixels next to the
  stage march to the nearest depth about them (3x3): the resolved colour holds far twigs the jittered depth missed,
  unfogged black specks along Komarov's tree line. (4) The volume is lit before the particles over the resolve
  (they read last frame's froxels). Shots vs main (`/tmp/night/volume-fix`): the 4 fixed 0.016-0.12; controls day
  Gabiria, golden 532, night Sardian under 0.0007; rain Falstone 0.0066 (the haze under the horizon, same fix as 1).
  With fog off at night the headlights still light the volume's air (`BEAM_AIR`, 40 m), but the clear base air is
  too thin to show it: the old beams pass's glow in clear air is gone by design.
- The volume's lit map is its own history, so a number that is not finite stays and the filtering spreads it: the view
  outside went black within seconds of night driving (#38, 2026-12-27; `beam` divided by 0 on the exact cut-off, about
  one froxel in 250 frames at 256x120). `beam` is held off 0, and `kept` in `volume.wgsl` stores only finite numbers.
- `moonlit` holds its height off 0 (`clamp(dir.y, 1e-6, 1.0)`): Mesa's Intel compiler (26.2.4; the same rules are in
  26.3.2) compiles `sqrt(clamp(sin(x), 0.0, 1.0))` without the clamp, `max(sin(x), 0.0)` too, so the sky tables were
  NaN below the horizon, the stage and the car preview black (#40, 2026-12-27). The horizon's night sky moves 0.05 %.
- The backdrop's sky occlusion is weighed against its own meshes alone, not the strip it continues under (with the
  strip as cover its vertices went near black, 41M raised camera, 2026-10-27; `renderer/occlusion.rs`). The strip's
  own occlusion is unchanged; load +0.0 to 0.1 s (Semetin 0.2 to 0.3 s).
- The backdrop's sun lookups sit 80 m higher along the ray (`lifted` in `shader.wgsl`), so the stage's edge and
  trees tens of metres over the backdrop do not shade it while farther ridges still do (41M raised camera, 12:00 and
  17:30, 2026-10-27). The other way, its casters sit 200 m lower (`sun::backdrop_drop`), so the backdrop casts
  nothing on the stage ground it lies over (the Capo di Feno patch: a sea sheet 120-200 m over the ground; 200 m
  clears it, Valstagna's gorge still shades the strip). Frame and load time within noise (41M 0.94 to 0.97 ms, Capo
  2.50 to 2.53 ms at 1440p). Past a map's far plane those casters are clipped, not held on it (`vs_sun`, 2026-11-01):
  a held vertex bent its triangle toward the sun, so under a low sun the near cascades shaded the road the world layer
  lit, with a lit band from the 14 m split that moved with the car (Torre Vecchia 337M 05:30 cockpit replay). 31 of
  the 34 reference shots byte-identical, 3 by 1 to 10 pixels at 1/255.
- Panorama backdrops: on 60 of 356 installed community stage folders the backdrop is at least half upright faces, on some a
  ring of photo strips with alpha sky (462-467 Odry: 4 items, 22 triangles, 2.5-2.8 km out, white vertex colour,
  `HOR_2`/`Hor_11` 4096x512; also 138-140, 149, 166-169, 436). Where the eye is above a strip's top the sky dome
  shows below the horizon: it takes the horizon's light there (`SKY_HORIZON` in
  `shader.wgsl`), not the tables' grey ground (also seen from crests on retail 41M, 45O, 61M) (2026-10-27).

## Time of day and night

`--clock HH:MM` (`relight.rs`; each variant letter is its own bake, so the bake's sun is fitted from the vertex
light). A solar model per rally moves the sun. Below -7 degrees: night (`night.wgsl`, `lamps.wgsl`): moonlight, the
lamps as main or dipped beams with a shadow map, stars, wet-road lamp glints. Shared bakes with M names (73, 83-89)
probably fit the wrong hour.

- Sky cover steps, thinnest to thickest (`atmosphere::Clouds`): clear, dimpled, partly, broken, heavy (the launcher's
  Clouds box; the old `light` reads as broken, the same look). Survey (2026-11-19, `cloud_survey`, opaque over the upper
  sky, 4 fields x 3 eyes): clear 14 % (few; chosen, 0 % since 2026-11-20: `cloud_layer` 0, the cirrus' veil alone, the
  sections' own clear rows keep their face's 0.15), dimpled 18 %, partly 47 % (scattered), broken 77 % (5-7 oktas), heavy 97 %
  (overcast). The survey reads the marched layer and the cirrus only, not the dimpled sheet, so dimpled's 18 % is its
  few low cumulus (cover 0.2) alone: the sheet's own cover is not measured. The 800 m broken stratocumulus is `broken`
  and the section's own `lightcloud` rows.
- The dimpled sheet (`dimpled` in `cloud_volume.wgsl`, `cloud_params.shape.w`, `cloud_volume::layer`): altocumulus 3.6 km
  up, soft mounds of 230 by 290 m (each its own size and depth, merging) turned to the wind, in places lined up in rolls
  across it (undulatus), bent by a broad warp; patches from the cloud field, where the cloudlets also shrink toward the
  edges; optical depth 0.9 at a mound's middle and 0.15 between; lit as a thin sheet (sun forward scattered through it,
  each cloudlet's side toward a low sun lit, the far side shaded), between the march and the cirrus. Toward the horizon
  the cloudlets blur into an even veil as a texel (the angle to the march's or dome's neighbouring texel) spans a quarter
  to 0.8 of one, and the sheet fades out from 24 to 60 km (`VOLUME_REACH`): at 1080p and 45 degrees across, cloudlets
  above about 13 degrees, streaks down to about 4 (no aliasing in stills; motion not checked). A fixed 0.0022 rad texel
  and a 30 km reach left the sheet only above about 20 degrees, out of most chase and flyby shots. From the WMO atlas and descriptions of the mackerel sky: Ac elements 1-5 degrees wide, rows across the shear
  in undulatus, gaps (perlucidus), thinner translucent edges, at low sun the sunward sides lit. Tuned by eye on Odry and
  Komarov (2026-11-19).
- The marched clouds toward the sun (`volume_sun`, 2026-12-10, after FableFlight's `cloud_phase`/`cloud_glow`, MIT,
  `references/README.md`): a diffraction peak (g 0.97), light diffused through the body still going away from the sun
  (g 0.85, falling slowly with the depth) and a silver lining at thin edges (g 0.9), added to the two-lobe phase and the
  even diffuse light. About 1 % of a cloud's light 90 degrees off the sun, none behind the eye. Joux Verte partly, sun
  fixed in view (`RBR_SUN_AT=14,163`, camera pitched up 12 degrees): the cloud before the sun warm and glowing where it
  was flat grey, crop mean 189 to 197; ground and exposure unchanged. Eight golden and day shots and four look-back
  chases (sun out of frame or 3 degrees up, 20-40 km off): RMSE at most 0.05 %, 3 byte-identical. Pre-existing: the
  sun's disc shows as a faint ring through the thick cloud (both builds).
- Moments (`--sun best|golden|midday|dusk|night`, `relight::Moment`; the launcher passes it instead of a clock, `--clock`
  wins; the launcher's default is best; the settings' old `dawn`, `morning` read as best, `afternoon` as golden). Midday,
  dusk, night are where the sun stands (`hour_at`). Best and golden are found on the stage: `sunlit.rs` (CPU ray test from
  driveline points every 10 m, 1 m up, against world and backdrop casters, cut-out texels via `foliage::Cut`, grass tiles
  left out; 0.3-2 s) gives the road's sunlit share. A placed model is one entry in the rays' grid and one tree of boxes for all its
  placements (2026-12-30): an entry of 50 bytes a placed triangle filled 31 GB and the swap on Tossa Nord (968 million) and the system
  killed the drive. 24 suns on two stages reach the same shares as before; 7.6 s and 5 GB are 0.5 s and 0.1 GB on Lebiez, and Tossa Nord
  takes 1.1 s and 0.6 GB. `Clock::best` takes the sun of 10 to 45 degrees (morning or evening,
  capped at half the day's highest) reaching the most road; `Clock::golden` the lowest of 6 to 20 degrees reaching 40 %,
  else 80 % of the best. On 532, 450, 462, 580 the 6-degree sun reached 3-27 %; golden now 21-43 %, best 32-65 %. The
  viewer resolves it before the build and gives the start board the hour; the replay header keeps `--sun`, so a replay
  re-solves it. Thresholds and bands are our choice.
- Stated north (ours, 2026-11-20; `Atmosphere::north`, `settings.ini` `[ReRbrAir]` `north=0, 0, 1`, spaced commas: BTB
  reads `0,0,1` as decimal commas): a stage that states it has its bake sun's compass from it (east half the morning's),
  so `Clock` turns the sun as `north - compass`, whatever the letter. Without it (the plugin's stages) the bake hour is
  the letter's side at the bake's elevation: converted stages, prepared as `_M` with a compass-102 bake sun, were 4
  degrees off at 46 N and 26 at 62 N, and would be about 150 as `E`. `RBR_SUN_AT=elevation,compass` (viewer, a stage
  with north) fixes the drawn sun for comparisons with another renderer; the light stays the clock's.
- Stated time of day (2026-11-15; `Atmosphere::stated_time`, `TimeWord::parse`, `relight::stated_hour`): the chosen
  section's `Comment`, else (no time word there) the stage folder's name, read as night, dawn or sunset by whole words
  (night/noche/nuit/notte/nacht/yö, "dark" alone; dawn/amanecer/aube/alba/sunrise/"start of the day";
  sunset/atardecer/dusk/crepusculo/tramonto; CamelCase split, `alba` and `noc` not in names; plain morning, noon,
  evening and weather words ignored). Night starts at 23:00, dawn and sunset where `relight::solar` at the stage's
  site has the sun 2 degrees up; `Clock::new` gets it as a given start (no `lift`), and `with_start_time` gives the
  start board the same hour. `--clock` wins; a live command with `--start-time` or `--championship` keeps the bake's
  hour as before. The viewer prints `clock: H h from the clock|comment|name|bake`. Installed (RSF `Maps/`, checked by
  `atmosphere::tests::every_installed_comment_with_a_time_word_is_read`): 189 night, 63 dawn, 41 sunset sections
  (106, 57, 37 stages), 4 stages by name (126, 401, 466, 467, all night); the weather presets alone reach few of
  them (`--sky` or a weather row names the section: 131 Peklo's `131O_E_lightfog_heavycloud` is night).
- Variants are one stage under another light: the same geometry (99-100% of vertex positions) and textures but the
  sky, the vertex light, the shadow light maps (`shadow_0.dat`) and the section (2026-10-23, every installed variant).
- Every stage is relit (`--no-relight` keeps the bake): at `--clock`, else under the bake's own sun at its hour
  (where the rally's path never climbs as high, as on the British stages, the path is lifted to it), and the viewer
  gives the start board that hour (`--start-time`, not on a championship stage).
- The start board (ours; `start_board.rs`): red during the countdown, green for 5 s from the go (none on a jump
  start's go), unlit lamps darkened to a quarter. Lit lamps glow at any hour, the digits by night and dusk, still
  fogged (2026-10-27, track-54_E). Since 2026-11-05 the lit lamps shine at 2500 cd/m2 (an LED display's) in their
  signal's colour (`start_board::LAMPS`: red, a 505 nm green), not their texture's pale red: 45N countdown, the red
  lamp by day saturated red (was salmon), at night a red glare about a bright core (was a flat cream square). A
  signal's 12000 cd/m2 drew it pale by day (255, 205, 164; GT7's chroma fade past its peak).
- Baked shading lives in three places. The shadow light maps paint the bake's cast shadows: they are neither loaded
  nor used (Semetin 176_M: 165 maps, 350 MB; not read at all since 2026-12-03); the cascades, the far layer and the world layer
  (`sun::world`) cast for any sun, and at night for the moon (no measurable frame cost, 2026-10-25). The backdrop
  takes no sky occlusion (baking it left it near 0 for +0.1-0.3 s load). The vertex light less the bake's sun is the
  ambient occlusion; the computed one replaces it (the bake then gives only the hue, so the crowds'
  saturated clothes are not lifted past their texture). No stage paints shadows into its track textures (every
  installed variant, 2026-10-23).
- The stage's own sun is the fitted bake sun (`relight::own_sun`): 40 variants' old `SunDir` lay over 20 degrees off
  it; below r 0.35 the author's stated sun wins (BTB scene, RSF or retail `SunDir`; 6e).
- The eye's white balance (`day_light` in `skylight.wgsl`): CIECAM02's degree of adaptation `D`
  toward the open ground's light, less toward a warm one (user's call, 2026-11-01): `D` falls to 0.4 of itself as that
  light's red over blue grows to 1.35 times noon's. At full `D` a low sun's warmth was balanced away (Torre Vecchia
  337M 05:30, sun 13 degrees up, its light 2.13 times noon's red over blue: the lit road neutral, the shade 0.45 in
  linear light; frames 0.78-0.89), now 0.84-0.95. Noon, overcast, twilight and night keep the full `D`: 23 of the 34
  reference shots byte-identical, the golden ones 0.3-1.4 % RMSE (Komarov's lit snow warm), fog 0.01-0.13 %.

- Night albedo (`night_albedo` in `night.wgsl`): textures times vertex luminance over the bake's open-ground light,
  clamped 0.3-1 at 0.25 (0.14 on 45_O to 0.39 on 10_O).
- Headlight beam (`beam` in `lamps.wgsl`, ours after the ECE patterns): dipped, cut-off 0.7 degrees down, reach about
  60 m; main (the default, as rally cars run stages), dipped plus an axis lobe of 5 times the hot spot, 1/e at 4
  degrees across and 2 up, reach about 130 m.
- The lamps' light in the air (history, `fs_beams` of the deleted `light_shafts.wgsl`; the volume's lamps do it now): quarter-size ray march at night and dusk (Kulla and
  Fajardo 2012): 1.36 ms at 1080p. The main pass keeps its depth whenever the post pass runs (else the beams marched
  120 m of fog over the cabin).
- The beams' air followed our fog choice (history, `air::air`, the volume's density floor, deleted 2026-12-19; 2026-11-16): fog off clears the section's light fog
  as it clears the mist, never above the section's own air. It had ignored the choice, a white veil over the road
  ahead (Sardian 3300, Custom weather: 8.8 to 2.2 % of the road area clipped; the damp and wet roads, darker, had
  raised the exposure further). Tried and dropped: a meter that holds the exposure down by the 95th percentile at
  night (little once the veil was gone). Damp and wet roads under our beam darken, as they should.
- History (`beam_phase` and `fs_beams` deleted 2026-12-02; the volume's lamp lobe `LAMP_G` has no rain reversal): the beams in rain scatter toward an eye facing the lamps (2026-11-23): `fs_beams`'
  Henyey-Greenstein lobe is brightest looking along the light's travel (0.3), which shows the beams from the seat in
  fog; while rain falls (our choice or the section's preset, not snow) it is reversed at 0.3, as drops scatter
  forward. The fog's lobe had laid a white wall over the road on main beam (rain Luceram 131 cockpit 22:30, beams
  off: the road clear, so the air was the wall, at only 2.2e-4 per metre). Tried: 0.6 reversed, the beams all but
  gone. Shots: night Luceram 131 cockpit RMSE 0.061, 35 byte-identical; night rain fly-by: the lamps glow more.
- The rain mist's lamp light covers the near air only (`MIST_LAMP_SPAN` 25 m in `rain.wgsl`'s `fs_mist`, 2026-11-23):
  the lamps' light 25 m along the ray took the whole ray's mist cover, so a far hill seen through the main beam over
  Luceram's wall was a flat grey slab cut out by its outline and the wall's (night Luceram 131 cockpit; gone with the
  term off, not with the stage's lamp light dimmed by the fog). Now that light takes the cover of its 25 m alone.
  Shots: night Luceram 131 cockpit RMSE 0.034, three rain shots under 0.00001 (rounding), 32 byte-identical; night
  rain fly-by 0.00015.
- The beam's patch on the road is real contrast: some 20 lux on a bank facing the car against 0.1-0.3 lux of moonlight,
  6-7 stops, past what one exposure shows. Local exposure takes 0.8 of the excess over 2 stops (`LOCAL_GIVE`, 0.6
  until 2026-11-16; 36 shots: means within 3 levels, clipped 3.5 to 2.3% on Gabiria's night chase, 12 to 3% on Comb
  I's low sun, no halos seen). Tried and dropped: centre-weighted metering (Gaussian 0.2-0.35 frame heights, up to 9
  times): the patch clipped about as much, its surroundings and the day cockpits darker (luceram 61 to 49).
- The night's light is a moonlit night as the adapted eye sees it: clear, the frame's mean about 11 of 255 from
  40 m up on 44E, falling with cloud cover squared to 0.4 under heavy cloud (2026-10-23: 44E, 45O, 21O, 41M)
  (`night.wgsl`).
- Our tyre marks take the moon and the lamps (`mark_light`).
- With the physical light the moon is the real one for the rally's date in 2004 (`relight::lunar`, decided
  2026-10-24): light by phase (half moon 0.09 of full), none below the horizon.
  2004's nights: arctic 0.35 of full, Mont Blanc 0.07, USA 0.78, British, Australia and Japan moonless. The disc shows
  its phase; the game-bright path keeps its full moon opposite the sun.
- With the physical light twilight and night are the day's path: the sky's tables run at every sun elevation, the moon
  (0.27 lux full) is the direct light from 1 degree down with 0.002 lux of airglow, and night from -18 only turns
  on the night-only effects. The lamps light in lux (dipped hot spot 20 000 cd), only in pipelines built with them
  (45O, 2026-10-23: -6.4 degrees 5.0 lux, -9.9 0.07, -13.3 0.006; frame mean 92 at 17:30 to 14 by 18:25, holding to
  23:00). Rod vision (`rod_vision`): moonlit ground turns blue with dim greens and reds kept, the headlit road stays
  neutral, by day at most 1/255; the meter bins luminance from -14 to 18 EV (in pre-exposed units twilight went
  black). At half strength since 2026-11-19 (`ROD_STRENGTH`, Filament's `nightAdaptation`; user's pick of 1, 0.5
  and 0): in full the night Gabiria chase's dark ground read violet (dark pixels' saturation 0.75, now 0.57; 0
  leaves the moon's warm brown, 0.35). Night shots' means +0.3 to +3.5 levels; other shots RMSE under 0.002.
- With the day's light the lit draws outside the car shade as the stage (`day_lit` in `shader.wgsl`): linear albedo,
  Lambert under the day's sky, sun and ground maps, plus the sun's highlight; paint and glass reflect by Schlick's
  F0 0.04. The game's Ka, Kd, Fresnel limits and `LIGHT_SCALE` are off that path (they put the car at a fifth of the
  stage's light). The windows now show the interior. Frame time unchanged (2026-10-24: 176M, 41M, 45O chase).
- On that path paint and glass are a clear coat (`shader.wgsl` `COAT_ROUGHNESS` etc.), mirroring the 128-texel
  surroundings cube, still drawn beside the probes when the car is seen from outside (one face every 3 frames, 0.10
  ms). Fiesta R5 and GR Yaris on 103O at noon: 5 to 16% of pixels over 8 of 255; cockpit and additions off byte for
  byte (2026-10-26). Tried and dropped: bonnet SSR over the cube (little change); per-vertex car occlusion (needs
  the car in the prepass).
- Car look (2026-10-28, `car_look` in `shader.wgsl`; day's light, not in a cockpit's mirrors): the body's ambient
  and bounce light times an analytic occlusion in model space (sills, arches, underbody); a second sun lobe, pigment
  saturation 1.25; rubber by texel luminance, the rim a rough mirror; contact shadow 0.4 to 0.7 (0.4 in the cockpit
  view). gab-lit scene pass 3.01 to 3.06 ms; cockpits and additions off byte for byte.
  Round 2: the car's opaque reflecting draws are in the main view's depth prepass and shaded by the outside pipeline
  (`DrawPass::CarMain` in `renderer/pipelines.rs`), so the stage's contact shading sees the car; `Equal` depth
  there turned
  the Yaris's LED strips black. The coat mirrors half of a procedural far field (`horizon_mirrored`), so panels show
  a band over a dark one.
- Car look round 4 (`lens` in `shader.wgsl`): a lamp's lens is a reflecting lit draw with no dirt map (the M3's
  headlights are class-1 textured discs, no glass mesh): a sharp Fresnel mirror with the bright texels as chrome;
  the Yaris's LED strips are not affected. Tyre dirt falls off above 0.08..0.3 m over the ground, rubber only.
- Rain on the paint (`wet_paint`/`wet_base` in `shader.wgsl`; only with rain on wet roads, so damp, dry and
  additions off are byte for byte (dry overcast 3 pixels of 2M one level off, the codegen)): clear-coat roughness
  halved, base 15% darker and 40% more saturated (negative channels clamped: they made yellow decals lavender
  through `pow`); beads and streaks tilt the reflection's normal in the car's model space, faded out over 6 to 18
  m; the body is shaded low down (it has no ambient occlusion). Scene pass on the Luceram fly-by (1080p, ultra)
  1.73 to 1.74 ms (2026-10-28); the cockpit view's exterior paint past the A-pillar changes too, the cabin does
  not.
- Overcast is the section's cloud word, not `UseFog` alone (which also marks fog under a clear or broken sky: those
  now have their sun). Under it the tables hold the CIE overcast sky, giving up-facing ground a quarter of the clear
  sky's light (Kasten and Czeplak 1980); 45O wet mean 92 to 95; dusk to night smooth (2026-10-24).
- With the day's light the roads with a specular map reflect as a rough dielectric (`with_specular` in `shader.wgsl`,
  retail only): the game's `road_shine` stays beside it (the gravel's stone detail). Frame
  time ~0 (2026-10-24). On all ground it cost 0.5 ms for a few percent; on leaves the crown normals turned the canopy
  white.
- BTB roads with `ReRbrSheen` (`Surface::sheen`, `with_sheen`) take the same road reflection (`road_reflection`) at the material's
  roughness on the bumped normal, weighted `smoothstep(0.6, 0.9, v.wet.x)` (tarmac), the material's strength of the way from the diffuse to the reflection (`mode.sheen.y`; 1 physical, the AC import's 0.1, `btb.md`), in place of the
  Blinn-Phong highlight there; the viewer marks the roads (`mark_surfaces(maps, grass)`) for it without the grass. Retail output
  byte-identical (3 reference shots); scene pass +0.04 to 0.07 ms on Roure and Sa Calobra, load +0 to 0.5 s (2026-11-19).
- One road reflection (2026-12-17, `road_reflection` in `shader.wgsl`): retail `with_specular` and BTB `with_sheen` both
  reflect over the near road's relief (`Relief::water`): the stones' slopes tilt the normal and the tops are smoother than
  the gaps (`ROAD_GRAIN` 0.5 of roughness per unit of height from the middle), so the glare toward a low sun keeps the
  aggregate within the relief's 30 to 60 m; past it, or with the relief off, the road reflects at its mean (the same as
  the old terms; not rendered). Why: a dry road's glare is physical (CIE R3: into a 27-degree light at the driver's grazing view about
  12 times the diffuse; GGX at 0.75 gives about 8), but drawn as an even sheet on the smooth normal. 41 at 6000, chase,
  16:00 into the sun: near road speckled by the aggregate, mean unchanged (151.6 to 149.3); 09:00 sun behind RMSE 0.003;
  AC imports (0.1) RMSE 0.0007 to 0.0023. `ROAD_GRAIN` 1.5 showed the tile's repeat on Akina. Open: the far glare clips
  (41 into the sun: 24 % of the mid road and 70 % of the far past 250; diffuse alone 197 there), the exposure and tone
  curve's, not the reflection's. The game's `road_shine` on tarmac: RMSE 0.004 at noon, ~0 else, kept (gravel's stones).
- BTB multilayer (`ReRbrLayer*`, `Surface::layers`, `layered` in `shader.wgsl`): the diffuse, mask and four details are bindings 13, 8 and 9..12 of
  the draw's group (separate 2D bindings, not an array: the details differ in size and format; a draw without layers binds the white
  texel and `DRAW_LAYERS` compiles the code out). Fragment sampled textures: 14 before, 20 now (`gpu.rs` asks the adapter's limit, past the default 16). Texture
  0 stays the material's bake, which the grass and the ground detail read on the CPU. Details sample at `layer_axis(w, m, off)` with `w` the stage
  `(x, -z)` and `off` the origin's share (f64 on the CPU, `stage::btb::layered`): `w` is split in a multiple of 1/16 and a rest so the
  product with a scale of 100/m stays exact to a texel at 4 km, wrapped to 0..1, with `textureSampleGrad` on the unwrapped gradients (no mip seam).
  Sa Calobra scene pass (1600x900, `--profile`, 3 runs): road and rock view 1.89 ms before (and 1.91 ms for the new viewer on a stage without the keys,
  whose picture is byte-identical to the old viewer's, as is retail `track-10_O`) to 2.00 ms; road view 1.55 to 1.63 ms.
- `layered` with `ReRbrLayerUv` (`mode.layer.x` 3, `layer_uv()`): details at `uv1 * scale` on the gradients of `uv1`, weights from the vertex (`specular` xyz,
  chain mix), no mask sample.
- `ReRbrLayerRise` (`mode.layer.z` 3, `layer_risen`): Assetto Corsa Rally's blend, each layer over the ones before it where its height
  and weight pass theirs (`notes/btb.md`).
- `shade_stage` skips `terrain_detail`, `terrain_even` and `terrain_bank` on every draw with layers: they read texture 0, which is the first layer or the
  small bake there, and laid it over steep triangles as flat patches (DiRT Rally's banks, then Assetto Corsa Rally's). Assetto Corsa's stages have a BC7 bake,
  which never took part: 15 views of three stages unchanged.
  Draws without the key are unchanged (reference shots, RMSE 0, `notes/dirt-rally.md`).
- The clock's ambient share and tint scale the stage's display colours, so its light is them to the 2.2; day frames
  byte-identical (2026-10-20).
- The headlights' shadow map has its own layer of the sun's map (`sun::LAMP`), so the lamps cast at dusk too, beside the
  sun's cascades.

## Car

`car/` reads `Cars/Cars.ini`, the `.sgc`, `<car>.ini`, `<car>_shaders.ini` and textures.

- Normal maps (ours, converted cars, 2026-11-24): a material with a `[<material>_bump_bitmap]` section (`car_parts::bump_path`) draws with
  `Surface::normal` (the stages' `bumped()`, uv0, strength 1); `shade_car` lights and reflects with the bent normal, and the diffuse alpha of an
  unblended such draw scales the sun highlight and the cabin sheen (`gloss`). No retail car has the section; stock shots are RMSE 0.
- State per `SShaderMaterial::SetupRenderState`, order wheels, opaque, transparent (`car/shading.rs`): an opacity
  channel means blend, test `> 0`, no depth write; `CarPlastic` writes depth, two-sided; `CarIntGlass` two-sided,
  and opaque without one (the 911 GT3 RS (2010) RGT's inner door panels, the only installed pack with that, 2026-11-01).
- Ours: a set whose own body or cabin is missing takes the other set's, renamed in memory (`car::share_parts`,
  2026-12-25): inside `e_body` for `i_body`, outside `i_internal` for `e_internal`, the ghost `e_body` for `ghost_*`.
  Our cars' models hold each once (half the meshes' megabytes; pictures of the five equal to the pixel, the ghost's too);
  an older ReRBR draws such a model without them, so its pack needs `min_rerbr`. All RSF and retail models have their own
  parts; 22 converted ones (DiRT, AC) had no ghost and now have one. The lamp pod and the steering wheels stay doubled:
  sharing them saves 0.7 to 1.7 MB a car and would change 12 installed cars.
- Not drawn (`car/`, `CHH_Car::Render`): `ghost_*`, `texture_*`, `Plane_*`, switched parts not in their state,
  the wheels and spare wheels of the tyre classes not fitted (Tyres, below), `k_` and `d_` parts; the interior `i_*` only in the cockpit, the bonnet view draws the
  exterior (user). `--hide-wheel` drops the interior parts the steering turns (one mesh on the 911 SC Grp4 and the
  i20 WRC 2020, dash and gauges kept).
- The steering wheel is the interior meshes whose node is `i_steeringwheel` (`MeshDamage::steering`), not the meshes
  centred near the node: rim and column in one mesh have their centre off the hub (Delta HF 4WD GrpA 0.17 m; the old
  0.12 m match missed it, the Escort Cosworth, Focus 2006, Impreza 95 and Polo R5 too; `tests/steering_data.rs`, 42
  installed community cars, all with the node). Delta frames: wheel static before, turning after; Escort, Clio R3 and M3
  cockpit shots byte-identical.
- Lighting per class from `<car>_shader_settings_clear.ini` with the stage's light (`car/shading.rs`); Schlick
  `F0 = 0.125` (`c91`). `c41`, `c67`, `c68`, `c90` unproven.
- Reflection: a 128-texel surroundings cube, as the game's; the load-time probes (`renderer/probes.rs`) for the
  car's ambient and sun occlusion, wet roads and water.
- Car shadow: our soft contact shadow, always (the game's `car_dpshad2.tga` decal, `RenderShadows` 0x605670, was
  removed 2026-12-03, user decision; `car_dpshad2.tga` is no longer read).
  Its map is 1024 a side at `--detail low` (2048 otherwise, `shadows::shadow_size`, 2026-12-16): M3 Pro 1080p Low
  0.45-1.1 ms a frame less on 4 scenes, stills RMSE under 0.005 against 2048.
  Each layer is drawn into a corner of it (`shadows::drawn_share`, 2026-12-17): the contact's at half a side, the sun's
  whole, and at half only seen from outside at `--detail low` (until 2026-12-25 at every detail: its 6 mm texels stepped
  along a shadow's edge on the paint at 4K). 580 replay at Medium 1080p, `car shadow` chase 0.40 to 0.23
  ms, cockpit 0.45 to 0.37 (low-end proxy, below: chase 1.24 to 0.67); chase frames under 0.01% of pixels 10% apart.
  The cockpit keeps the sun's layer whole: at half the foot of the A-pillar and the dash's corner take the sun where the
  whole map shades them (580 cockpit, user-reviewed sheet).
  Tried and dropped (2026-12-16): a 1024 texture cap at Low (foliage and road visibly softer, Pine Ridge) and holding
  the sun's cascades until the slice leaves them (gains only on a still view; characters' shadows go stale).
- Playback (#26, `playback/frames.rs`): steering and camber follow the outward body-frame axle, negated on
  the right to give model +X. The hub's forward stays horizontal in the body frame. Only the tyre and rim roll.
  RSF drive2/5 step 9700 gives front steering 14.98° and 14.71° from the recorded axles.
- Tyres (ours, 2026-12-18, `car/tyre/`, `car::load_fitted`, `tests/tyre_data.rs`): the car draws the wheel set of the
  fitted tyre's class (`e_wheel_<tarmac|gravel|snow>_<side>`; the tarmac set where a model lacks the class's four) and,
  on it, rubber made for the tyre's kind (the game's 0 to 6) in place of the model's. The viewer takes the tyre from
  `--tyre N`, else the live command's `--tyre` (the launcher always passes it), else its `--school` lesson's, else 0;
  `--tyres model` keeps the model's rubber; it prints the set and the count, or why the model's is kept. Other
  loads (`car::load`: the launcher's preview, the ghost, the interior) are the tarmac wheels as modelled.
  - Why made: no installed `tire` material has a bump map, the tread is a texture on a cylinder, and one model in
    116 has its tyre as a node of its own; the class the physics runs (dry, damp, wet) never showed.
  - The cut (`tyre/shell.rs`): a wheel's triangles joined through welded vertex places (0.2 mm) fall into parts; the
    carcass is the part that reaches the radius, spans the width and stays clear of the hub. Texels tell the rest
    (a 256 px mip, `shell::look`): faces of a blended material with no alpha are left out (RSF's `invisible`
    materials hold other wheels' shapes, Lada VFTS), a rim's lip welded into the carcass stays (bright or coloured
    rings under the wall's middle, XSARA), and a tyre welded to its rim is cut at that lip where the wheel's face
    under it shows as a rim. A wheel that fails keeps the model's tyres on all four. The cut at the lip goes by the
    middle of a triangle's radii, which a ring's two triangles share: by their centroids it left teeth of the
    tyre's wall on the rim (Lancer Evo II and Xsara WRC snow, Manta tarmac).
  - Made tyres, cars of 102 RSF and 8 retail: tarmac 91 + 8, gravel 97 + 8, snow 94 + 8. Kept: dark rims welded to
    the tyre (the i20s', Fiesta Rally2 and WRC 2019 on tarmac, the quattros, 911 SC RS, Celica TA64, Leon), a tyre
    in a rim's colours (quattro Grp4 tarmac), one bad size (Wartburg snow).
  - The tyre (`section.rs`, `tread.rs`, `mesh.rs`): a section on the model's beads, radius and width, lathed in 96
    facets, and the kind's tread as geometry: a pitch of raised blocks and ribs over a floor, 15 to 17 thousand
    triangles a tyre (the snow tyre 26 thousand with its studs). The treads are after rally tyres of each kind
    (Pirelli's catalogue pictures of the P Zero RA, Cinturato RW, Scorpion XR, K and KM and the Sottozero Ice J1
    side by side with ours), generic and with the name `RERBR` on the wall, no maker's: a slick with two narrow
    grooves and rows of short cuts (the cuts only in the maps), an intermediate of long swept blocks, a rain tyre
    of three rows of blocks a side between channels (the directional ones' point leads over the top, mirrored on
    the right), a zigzag of close blocks for dry gravel, seven rows of small slanted blocks for gravel, five of
    large lugs for wet gravel, and siped snow blocks with eight studs a pitch whose pins are geometry (4 mm out).
    The gravel and snow bands run 24 to 32 mm down the shoulders and their blocks end short of the band's end, in
    a step (`mesh::TAPER`), for the knobbly outline. Its triangles wind along their normals, the face the car's
    one-sided draws show; following the model's winding drew the Escort Cosworth's front tyres inside out (their
    model's wind the other way and are drawn two-sided), the only such wheels of the 110 cars.
  - Maps (`maps.rs`, drawn once a car and kind): a tread pitch (128 x 512) and half a wall (2048 x 256), each a colour
    map with the specular strength in its alpha and a normal map from a height in metres: block edges, cuts, sipes,
    studs; rim protector, serrated band, raised lettering painted white (the name large under the shoulder, the
    kind's small over the rim). The rubber is 5 of 255 bluer than grey: the stages' light is warm, and neutral
    rubber came out brown (as the models' own tyres do). Lit as the car's `CarTire` class with `FaceRole::Wheel`
    (spatter and dust as the wheels).
  - Wet rubber (`shader.wgsl` `WET_RUBBER`, every wheel's rubber, the models' too): by the stage's wetness 0.72 of
    its albedo and a specular strength of at least 0.7.
  - Cost: 0.1 ms of 2.2 drawn only with the snow tyre (XSARA on track 71, 1080p, 120 frames; 10.2 to 10.9 ms read
    back with either).
  - Seen on every car (2026-12-18): both right wheels of the 102 RSF cars on each class, 564 close shots with the
    whole car drawn, read as sheets. Left: thin points of the M3 E30's snow rim stand over the wall.
  - Tried and dropped: giving the lip's ring whole to the model or the tyre by what its upper triangles show: the
    306 Maxi, Impreza GC8, Clio III and R5 GT lost their rim's edge.
  - Tried and dropped: taking a wheel's faces of another class than `CarTire` as its rim, to cut tyres welded to a
    dark rim: cars of 102 with made tyres fell from 91, 97, 94 to 87, 92, 88 (many models draw part of the tyre in
    another class), and none of the welded ones was gained.
  - Open: the tyre's size is the model's, not the physics' (`notes/tyre-catalogue.md`); tyres welded to a dark rim
    keep the model's; a recording carries no tyre (`--drive` takes `--tyre`); the launcher's preview shows the
    model's tarmac wheels (at its size the tyres do not show).
- Tyre place (issue #26, `playback/frames.rs` `rest_places`): across and along the car a wheel sits at its model node
  at rest and moves by its physics tyre centre's motion (`anchor + HubOffset * axle`), the body keeping the mean offset
  of the centres. NGP's rest centres against the models' tarmac nodes (RSF packs, half-track, front/rear): 208 Rally4
  +39/+53 mm, Clio Rally3 +51/+49, 306 Maxi +47/+38 (out of the arches), Escort Mk II -143/-110, Golf II -83/-70, 911 SC
  Grp4 -84/-60 (under the body); wheelbase up to 11 cm apart (Impreza N14).
- Ride height (2026-12-22, #26): the body is drawn at the physics' own height, the model's origin at
  `-vecCenterOfGravity` as the original draws it (`CCar::Vf28x`, the golden ghost save; CAR1's body `root`), and each wheel at
  its tyre centre's height. Fitted to the models' tarmac nodes before, 8 of 9 RSF cars sampled on gravel sat 12-57 mm too
  low over their wheels (Fiesta WRC 2014 57, Impreza N14 46, Escort Mk II 31); the models' gravel nodes are mostly at the
  tarmac height, so they do not give it. Our own cars too (2026-12-28, #42): their physics' origin is on the ground at the
  tarmac ride, their models' 12 cm over it (`Race::model_origin`; on NGP the filled files have the model's own). Fitted to
  the nodes until then, their bodies sat 22-66 mm too low on gravel, and the Saxo, whose gravel ride is 57 mm higher behind
  than in front, had its front wheels 27 mm in the road and its rear ones as much over it. A recording has no root: its body
  is at the wheels' mean, its wheels at their centres' heights. Particles and tyre marks take the physics. The physical
  car's collision hull follows the same rule (`physical::fit_body_hull`).
- Wheel rest places (2026-11-11, `car/wheels.rs`, `tests/wheel_data.rs`): 10 of 108 installed models stack their
  tarmac wheels at one node (RSF's Fiesta Rally2 and WRC 2019, DS3 WRC, i20 R5, Rally2, WRC 2017/2020/2021, Polo WRC
  2016, Lada VFTS), turned for one side (i20s right, the others left); the Porsche 911 GT3 RS swaps its front and
  back names. The loader moves each to the first class whose four nodes are apart, matched to `Point_e_wheel_<side>`
  by nearness (the i20 WRC 2020's gravel `lb`/`rf` are swapped), and turns it by pi when it crosses sides.
  The sum of normals misidentified 50 same-side rims across the installed sets, including the Fiesta WRC 2014
  gravel wheels (spokes 104 mm out from the wheel node before the mistaken turn).
  Before: the car at rest (launcher preview) showed one wheel and three bare brake discs, and in a drive the stacked
  models' wheels of one side showed their backs. Wheels left where they are keep their node's turn.
- Brake discs (`e_brakedisc_<side>`, `_lit` too; under `e_wheelgrunk_<side>` in every model) move with their wheel,
  without the roll; drawn with the body they stood out of a rim the physics placed further in (i20 WRC 2020 front).
  The suspension links under the same node (`e_wheelhang/prop/stag`) stay with the body (the game's linkage is not
  ported). Centre the disc mesh bounds on the roll axis, keeping their lateral depth. The Fiesta WRC 2014's
  front discs sat 40 mm below the wheels' rest nodes (`tests/wheel_data.rs`, gravel).
- Not drawn: `pc_e_premove` (2026-10-28, `car/mod.rs` 0x1001e090): the classifier returns kind 10, which
  `FUN_1001e430` adds to no draw list (`cmp eax, 9; ja` at 0x1001e59d, `cmp eax, 8; ja` at 0x1001e61e).
  Community models give it a `Default Material` FaceBlock (40 of 583 installed `.ini`s; a 2.3 m white cube about the
  cabin), which showed as a pale panel behind the rear window in chase views (GC8 555, Clio Rally3, Fiat 131
  Grp4; Fiesta Rally2, M3 E30, Escort Mk II byte for byte).
- Stage and cloud textures get their mip chain completed to 1x1 at load (ours, 2026-11-04, the same
  `upscale::with_block_mips`, stored levels kept): retail stage textures hold 4 levels (a 512x512 one stops at
  64x64), so far ground shimmered without the upscaler, whose textures already have a full chain.
- Block-compressed car textures with no mip levels get a chain at load (ours, 2026-10-31, `upscale::with_block_mips`:
  top level kept, the rest box-filtered and re-encoded in the file's format). The Fiat 131 Abarth Grp4's 4096x4096
  livery, its 2048x2048 dynamic and its glass texture are DXT3 with one level and aliased in the chase view; its paint,
  dark green (0, 56, 8), reads grey under the overcast sky by the shared clear coat, its rear window's top strip is
  opaque green (0, 132, 51, alpha 255) and the beige dash panel is in its texture: the car's own art. Escort, GC8
  golden chase and the Escort cockpit byte-identical, Clio 0.001 % RMSE.
- Neutral car glass (user's decision, 2026-12-22; `glass_printed` in `shader.wgsl`, `glass::printed`): a window's
  translucent texels, painted as a tint for the game's look, neither darken nor colour the view, from inside or out;
  only what is printed on the glass shows, lit (alpha from 0.5, wholly at 0.75, or chroma 0.3 to 0.45). A window part's
  blended faces are its pane whatever their class (`car::tag_meshes`: the Clio Rally3's `i_window_*` are
  `CarTextureNoDirt`). The windscreen's dust takes the same rule (`Tints`). Measured, the model's glass alone passed
  0.65 (Clio Rally3), 0.81 (Fiesta Rally2), 0.95 (GR Yaris), 1.0 (i20, quattro) of the view in the cockpit; the pane's
  Fresnel (`glass.wgsl`) 0.80 to 0.91 stays. From outside the cabin now shows through the rear window (the Clio
  Rally3's exterior cabin reads a light grey).
- Glass seen from outside with the day's light (ours, 2026-10-28; `shader.wgsl`): the reflection takes its own
  weight. Only the window parts; the lamps' glass and the in-car view keep the old look. Tried and dropped: 1.7 px
  enlarged drops (aliasing speckle); lighting the cabin from outside (no visible change); the pane absorbing at least
  half the view (`GLASS_ABSORB`, until 2026-12-22, above).
  The water film's cells (48x24, `wet_layer` in `glass.wgsl`) add a soft layer, wiper-swept areas clearer; outside
  views only, cockpit byte-identical.
- Car glass seen from inside with the day's light (ours, 2026-11-29, user: the windscreen "reflects outside and
  inside"; the glass branch of `shade_car`): no reflection of the surroundings cube and no opacity from it. The ray the
  glass sends back from the eye goes into the cabin, which hides the outside the cube holds, so sky and trees lay over
  the view ahead; the glass has no reflection from inside (the windscreen's cabin reflection, removed 2026-12-03, below). Outside views and the door mirrors unchanged. User-tested in the M3 E36 cockpit; no shots compared.
- `CarIntGlass` in the in-car view with the day's light (ours, 2026-10-26; `shader.wgsl`): near-opaque texels (sun
  strips, visors) and coloured ones (the M3 E30's yellow banner at alpha 0.47) stay lit; the rest passes the view
  (neutral glass, above). Lit as in the game, a light texel (stage 52's `i_window_f`, grey 134 at alpha 85) greyed it.

## Lights

`lights.rs`. `CCarLightSystem` (`CCar+0x838`) emits `CSigCarLight` per lamp; `CHH_World::OnCarLight` 0x10068e30
swaps the `Predicate = on/off` parts and restarts the flare fade.

| Kind | Lamps | Switch box | On when |
| --- | --- | --- | --- |
| 1 | headlights | `light_lf/rf` | always (setter never called) |
| 3 | tail | `light_lb/rb` | always |
| 4 | brake | `brake_lb/rb/m` | brake to the drive `> 0.1` (`Set1e40` 0x4f1e40, pedal swap included) |
| 5 | reverse | `reverse_lb/rb` | gear index 0 (`Set1ed0` 0x4f1ed0) |

- Lit = kind switch, master word `+0xdc` and the lamp's works bit; the `lightglass_*` part and flare go with the glass
  bit. Live and sidecar: PEV1 kind 6. Otherwise brake from `CCar+0x4ec` past 0.1, no reverse or damage: the drive's
  gear index (`dri+0x54c`) and the lamp block live on the heap outside the recorded car block, and the payload's
  word 6 gear is the input's select action only (absent on auto-gear drives), so neither is in a recording; the lamp
  damage wants its own replay's kind-6 events (`particles::sidecar`, made with `rbr-standalone --events-out`).
- Flares (`InitLights` 0x10016fd0, `RenderLights` 0x100158b0; `lights.rs`): `<car>_settings.ini` `LightN`, key
  `kind * 4 + i`; additive quad 0.2 m toward the eye, alpha `facing * fade * 114.75`. Only the first record of a key
  with a `Switch = true` part switches. Ours: the headlight key (L) steps main beam, dipped, off (with the tail
  lights and the records it never switches, the pods' extra lamps: `lights::on`). A drive starts on main beam
  where the lamps light the stage (the pods' test, sun below `relight::LAMPS_FROM` at the start; the sun does not
  move in a stage), else off (`Headlights::at_start`, 2026-11-19, user). Ours: no flare is drawn (user, 2026-10-31:
  the Clio Rally3's sat over and outboard of its lamps).
- The shaders take 8 lamps (`MAX_LAMPS`); `lights::fit` (2026-11-19) merges the closest pair of one kind, beam and
  main until 8 are left (summed colour, intensity-weighted position, `Lamp::spread` in `colour.w` widens `lamp_shown`'s
  `LAMP_NEAR`), and drops the weakest only when none can merge. Before, lamps past the 8th lit nothing.
- Ours: the lamps show as their lit parts at their real luminance (2026-11-05; `Switch::glow`, `lamp_shown` in
  `shader.wgsl`): the kind's intensity (`CANDELA`: dipped hot spot 20000 cd, tail 8, brake 100, reverse 150) over the
  part's area along the car's axis (held within 0.002-0.1 m2), toward the eye by the nearest lit lamp's beam or signal
  pattern over the cosine (at least 0.25), at least 3% of the axis's, held under 30000 renderer units (half floats).
  It needs the glare (`hdr` below): the old 6% bloom spread it into a red fog. Was `LAMP_GLOW` 1.6 times the
  texture, a tail lamp's 0.3 of it by day (2026-10-31). The game's rear sprites read as blobs by day. The luminance
  goes into the draws' graded colour (`shining`, `to_display`); its first day it went in linear, so the frame drew it
  to the power 2.2 (a tail lamp's 90 units at night at 20000, a capped headlight's past the half floats): 45O night
  chase, the tail lamps' red glare now faint about their burnt cores, by day no change (their glow under the
  texture).
- Ours: a lamp's lit part the game never draws (on the `light` or `brake` box, or `Predicate = NotUsed`), named
  `e_light_lf_lit`, `e_light_lb_lit`, `e_light_brake_lb_lit` and so on, follows its lamp by name, with its unlit pair
  `e_light_lb` when that one's box does not switch it (`lights::Switch::of_part`, 2026-10-31; user: "whatever is
  actually realistic"). Headlamps of 42 installed cars now glow from the front, by day too (M3 E30's dipped outer
  lamps, Fiesta Rally2's units; day Gabiria M3 and golden Luceram Fiesta fly-bys 1.9 and 1.6 % RMSE, night front
  views a white glare). Tail and brake ones glow in the records'
  red (`LAMP_RED`), not their texture's (those taken by name since 2026-10-31, every one since 2026-11-19): the GC8's
  brake parts are white reflectors, pale red lit textures shone white at the lamps' luminance, the M3 E30's and 911 SC's lit
  textures light the indicator. 43 installed cars had dark tail lamps (night Sardian M3 chase); the GC8 brakes red
  (rain Sipirkakim chase 0.6 % RMSE), other reference shots byte-identical.
- Ours: a `_lit` part the game always draws (shown from the start, on no lamp's box: installed `Switch = false`, or a
  lights-on option's, `load` with `lit`) stays drawn and glows only while a lit lamp of its kind is within `LAMP_NEAR`
  (`Switch::of_drawn`, `steady`; the kind's number in `mode.glow.w` and `LampUniform.up.w`; 2026-11-05). Its lamp is
  its name's, else the `Point_light_*` nearest its centre within 0.3 m (pods, bars, bonnet lamps); names first, as a
  tail part's centre can lie nearest the reversing or brake point (Fiesta Rally2's and GC8's `e_light_lb_lit`). Of a
  part with lamp and body classes only the `CarLight`, `CarGlass` and `CarPlastic` faces glow (the quattro pod's
  `CarPaint` housing). This fixed the M3 E30's headlamps, dark at night since `load` with `lit`'s Lights_On option drew its
  lit parts always. Now glow: GC8 headlamps and tails (night Sipirkakim chase 3.6 % RMSE, fly-by 10.8 %, rain by day
  0.13 %; retail cars under 0.04 %; the GC8's tail part also covers the amber indicator band, which glows red), the M3
  E30's headlamps, the Fiesta Rally2's and M3's bars and bumper lamps. Still dark: the Fiesta Rally2's tails (the lit
  strip lies inside the opaque, always-drawn housing `e_light_lb`; the game shows that lamp by its flare), the quattro
  A2's pods (left out while its options tied; now picked, below, not yet seen), cars whose model has no
  `_lit` tail mesh (Focus WRC 2006, Delta HF 4WD, Lancer Evo II, Fiesta WRC 2014); MAZDA 323 not seen (not downloaded).
  The quattro's dark headlamps in Pengonpohja night shots past frame ~8000 are crash damage, not a regression (works
  bits 0xF0F to 0xC0C between frames 4000 and 8000).
- Ours: each kind's light at a luminous intensity (headlight hot spot 20000 cd, tail 8, brake 100, reverse 150); a lamp
  in its state since the drive's first frame is settled, not fading (2026-10-25). The rear lamps shine in a flat band
  after ECE R7.
- Ours: a lamp's colour (`lights::lamp_colour`, 2026-12-24): its Planckian colour (Kim et al.'s fit, linear sRGB) under
  partial adaptation (D 0.67), `kelvin(T) ^ 0.33`, brightest channel 1: 2900 K (1, 0.77, 0.52), 3200 K (1, 0.80, 0.58),
  4300 K (1, 0.89, 0.77), 5700 K (1, 0.96, 0.93). Until then 3200 K was the retail record's own 255, 255, 233 (about
  6000 K) and the newer types a blue tint against it (2026-11-15), so every halogen lit cold white.
- Ours: the headlamp type by car year (`lights::Headlamp::of_year`): a kind 1 lamp whose record colour is the retail 255,
  255, 233 takes halogen (3200 K, 20000 cd) before 1998 and with no year, xenon (4300 K) from 1998, LED (5700 K) from
  2010, both 35000 cd dipped; a record with its own colour keeps both. The lit headlamp parts' glow follows. The year
  comes from `--car-year` (the launcher's catalog car) or `--rsf-car`; added cars store it in `cars.ini` (`year`).
- The lamps' hue through the picture (2026-12-24): the anti-aliasing held the scene at 64 and the glare at 30000 channel
  by channel, so every lamp's core and halo came out white whatever its colour; both now hold the strongest channel.
  Rod vision's gain falls with the broad light about a pixel too (`rod_vision`, `around`): by the pixel's own light alone
  it turned the dim halo and haze about a warm lamp blue. A core past the hue fade keeps `HUE_LEFT` (0.35) of its
  chroma, so halogen burns cream and selective yellow pale yellow instead of white.
- Ours: a spec car's stated lamps (`lights::CarLights`, 2026-12-18, user's decision; the car description's optional
  `lights`, `notes/car-model.md`). The viewer reads them from the `--car-spec` file itself (`rbr-render` links
  `rbr-car-spec`; the launcher passes nothing). `headlamp`, `tail`, `brake`, `reverse`: a `colour` (0-255, as a lamp
  record's) or else a `kelvin` (`lamp_colour`), and a `candela`; each replaces every record of its kind, its own colour
  or not, and the kind's intensity, and the lit parts' and lenses' glow follows (`Car::set_lights`; a headlight's colour
  through its texture's only as far as that is yellow: the Focus 2006's red pod covers do not tint its beam's lens).
  `extra` (2026-12-24): the same for the headlight records past the car's own pair (`Id` 6 and 7: driving, fog, a pod)
  and the lit parts at their points (`Switch::extra`); absent, a record's own colour, else as `headlamp`. A stated
  headlamp turns the year's guess off. A lit part at a headlight's point that a tail lamp's box switches shines as that
  headlight (the pods of the Focus WRC 2006, Xsara WRC 2006 and Escort Cosworth Group A, of 120 cars: red before).
  `dash.colour`: the colour the car textures' own `_glow` masks shine in, brightest channel 1 (`Stage::backlight` to
  the mask's `Glow::tint`, sent in `mode.lamp` on faces that are no lit lamp's, `backlit`), less by the texel's
  saturation: it is the light behind the white printing, and a coloured needle or mark keeps its hue (as a plain
  product the Golf's orange needles and red line went yellow-green). A needle on a texture with no mask is lit wholly
  where its set's dials are (`car::light_needles`, 2026-12-24; the Alpine's, Lancia's and Sierra's plain colours stood
  black before lit faces). RBRHUD gauge faces, the start board and DiRT cars' lamp masks keep their own.
- Ours: the lit dials' light on the cabin (2026-12-24, `dial_light` in `cabin.wgsl`): the bake gathers the masks' lit
  printing into small lights 5 cm apart (`bounce::Dial`), each point takes them with one shadow ray each, and the
  vertex holds the sum (`sky_dir`'s high half). `DIAL_SPILL` (0.25) of the brightness shown: binnacle and wheel rim
  faintly lit, the road's view unchanged. The crew and its hands take none (their vertices hold the stage's sky there).
- Ours: a `brakedisc` part's lit state (`e_brakedisc_*_lit`, on the `brake_lb` box) is the hot disc, not a lamp: it
  keeps its texture and gets no lamp glow (2026-11-15). It had glowed white at 5000-27000 cd/m2 on all four wheels
  of the Celica TA64, Fabia RS Rally2, i20 WRC, GR Yaris Rally2, Porsche 911 SC RS, Delta HF 4WD, Focus 2006 and
  Escort Mk II whenever the brake was on (night Gabiria side view of the Celica, 20 % RMSE against before).
- Hard cars at night (2026-11-15, Gabiria 22:15 views; `examples/lamp_survey.rs` is scratch, not kept): right: i20 WRC
  17/20 (lamp as several face blocks: red tails, white reverse, brake bar), Fabia RS Rally2 (red/white tails, both
  headlamps), Celica TA64 (tail and brake lenses, same vertex count, each follows its own box), Delta HF 4WD
  (four tail parts, red brake lenses), Focus 2006 (tail and brake share the lens mesh: both glow, brake dominates).
  Wrong, by cause, not fixed: the Porsche 911 SC RS's tail, brake and reverse lit parts are 4-vertex quads in
  `CarPaint`, so they glow in the body paint's white, not red; the Escort Mk II's tail glows in a pale texture, and
  its `lf01`/`rf01` records (low, 0.33 m off centre, always on) light as two extra headlamps, which is the low and
  central beam origin; the Yaris Rally2's lit tail part is a 3-vertex sliver (its brake lens, 660 vertices, now
  glows for the tail too: the fixes below); the Focus 2006's reverse points `_lb` and `_rb` share one position (the car's file) and
  its front bar follows the tail box at 8 cd; the Celica's `lf`/`rf` records are `Active = false` with no switch box
  (its wing pods, always on, are the only lit records).
- Broken lamps by cause (2026-11-19, `examples/lamp_survey.rs` over the 50 cars with their own model, night Gabiria
  chase and fly-by shots of 18): (1) bare lamps, lit with no switched lit part at them, which the game shows by their
  flare alone: dark pods and ramps on 21 cars (DS3 R1, Delta HF 4WD, 306 Maxi, Fiesta R5, Rally3, Rally4, WRC 2014
  and 2019, 208 R2 and Rally4, Clio Rally3 and R3, ADAM R2, Evo X...; the DS3's extralights option only adds the
  points), dark tails on the Alpine A110, Fiesta WRC 2014, Delta HF 4WD and Yaris Rally2 (its lit tail a 3-vertex
  sliver), the lit strip hidden in an always-drawn housing on the Fiesta Rally2; (2) pale lit tail textures the glow
  drove to white: Escort Mk II, Fiesta Rally3, 306 Maxi, 911 SC RS, Impreza N14, Celica ST185; (3) forward lamps on
  tail records (kind 3, always on in the game; 255, 255, 100 or 233): the Escort Cosworth's headlamps and pods threw
  no beam and glowed red, the 306 Maxi's pods, the C2 S1600's headlamps again; (4) `MAX_LAMPS` 8 taken in record
  order: 41 cars lost pod beams, the Escort Cosworth its bumper lamps, the Fiesta Rally3, Clio R3 and Golf II their
  tail light, more while braking (lamps off drop out of the list). Retail cars all right.
- Fixes (ours, 2026-11-19, user: all four, lenses rather than flares): (1) the always-drawn `CarLight` faces, and
  `CarGlass` ones but the windows', within 0.15 m of a bare lamp's point (`lights::bare`, `lights::lens_of`,
  `car::light_lenses`) glow as its lens while it is lit, matched within `LENS_NEAR` 0.3 m (`lights::LENS` on the glow
  kind); at a tail or brake lamp the other one's unlit faces too (the Delta's brake faces lie on its tail glass), not
  the reverse lamp's (clear: 7 cars' glowed red); a switched lit part under `lights::SHOWN_AREA` 1 cm² along the car
  shows no lamp (Yaris Rally2 0.03 cm², Clio Rally3 tails 0.6 cm²); (2) every tail and brake part glows `LAMP_RED`; (3)
  a forward-facing tail record is an always-on headlight in its colour at the headlights' intensity, dropped where a
  headlight record has its point (`lights::forward_tail`). Seen at night: Alpine A110, Fiesta Rally2, Delta HF 4WD,
  Yaris Rally2, Clio Rally3 tails red; Escort Mk II, 306 Maxi tails red, not white; Escort Cosworth's headlamps and
  pods white with a beam; DS3 R1's pods. A lens mesh may span the car (the Alpine's and Clio Rally3's, 4 m): only its
  faces within `LENS_NEAR` glow, at the luminance of `LIT_AREA`'s largest area. Still bare (survey): lamps drawn in
  body classes (ADAM R2's pods, 208 R2's and Rally4's bumper lamps: `CarPaint` bulbs, not told from a housing),
  points off their mesh (Clio Rally3's pods), the Fiesta WRC 2014's tails (no lamp faces at them), no brake part on
  the Evo II (the 306 Maxi's brake glows through its unlit tail faces, so by day only). The Delta's four centre pods have no lamp record (dark in the game too).
- Ours: the lamps' first bounce off the ground (2026-12-18, `lamp_bounce.rs`, `lamp_ground` in `night.wgsl`; replaces
  `lamp_bounce`, two soft road patches per lamp, which only the stage and the cabin took): once a frame the CPU
  integrates the lamps' pattern (`beam`, `signal`, copies of `lamps.wgsl`'s, a test holds the constants) over the rays
  that meet the ground (a plane through the car's lowest point along its up; cached per lamp kind, tilt, height) into
  four headlight patches (bands 0-10, 10-22, 22-45, 45+ m ahead of the lamp) and one for the rear lamps (reach 25 m):
  flux times the ground albedo 0.15 (0.7 of it wet, `WET_DARKEN`), position, area (`Frame::bounce`). A face takes
  `flux G / (pi d2 + area)`, `G` the point form's two cosines far off and, by the patch's disc form factor, what a face
  takes from the lit ground about it (`(1 - n.up) / 2`) inside its reach (the point form alone gave 0.1-0.3 of the
  ground summed cell by cell near the beam). A face turned from a patch (a car's rear, a trunk's far side) cannot see
  the ground that patch lights, so it takes the lit ground's light only where it stands inside the patch's footprint
  (horizontal distance from its centre under the radius, a short soft edge), none outside (test: a rear face 1 m up
  takes exactly 0 from the four headlight patches, dipped and main). Only faces above the ground take it; Lambert, unshadowed, no air, no
  specular. Receivers: the stage (`lamp_sum`), the cabin (`cabin_irradiance`, still times `CABIN_LAMP_LIGHT` 40 and
  the face's sky share), `lit()` (car, crowd, characters; no `LAMPS` variant there, so a uniform gate, `Frame::bounce[10].w`,
  not the override). Off: `RERBR_NO_LAMP_BOUNCE=1` (pipeline override `LAMP_BOUNCE` and the CPU patches). Energy
  (tests in `lamp_bounce.rs`): dipped road at the hot spot (35 m) 0.66 lux; a white vertical face 2 m beside it, 1 m up,
  turned to the car 0.044 lux (ground summed: 0.053), main beam 0.09 (0.13), against 0.1-0.3 lux of moon; car front
  0.04 (ground 0.15, the worst receiver); rear lamps' 100 cd on a rear bumper 0.004 lux of red (road behind: 0.009).
  Shots (1080p, 7 shots, RMSE against main): day Gabiria M3 and Luceram Fiesta 0, golden Gabiria Escort 3.2 %, night
  Gabiria Fiesta chase 1.75 %, Luceram 131 cockpit 0.83 %, Sardian Clio cockpit 0.87 %, Sardian M3 chase 0.16 %; scene
  pass 2.92 to 2.89 (Gabiria chase) and 2.75 to 2.74 ms (Clio cockpit). Mean luminance (linear Y) of the dark ground
  and trunks about the beam (pixels under 0.02 with the bounce off, the car left out), main / off / the branch before
  the footprint / now: Gabiria chase 0.0060 / 0.0048 / 0.0066 / 0.0068 (a ring within about 120 px of the beam; all
  the dark pixels 0.0051 / 0.0028 / 0.0056 / 0.0057), golden Escort 0.0057 / 0.0051 / 0.0061 / 0.0063, Sardian M3
  0.0097 / 0.0097 / 0.0098 / 0.0098 (moon-lit: no change): over the beam-less look the old two patches add 0.0012 (Gabiria chase ring), the
  branch before the footprint 0.0018, now 0.0020: the new term is 1.6 times the old one, 13 % on the dark ground's
  and trunks' mean (0.0060 to 0.0068). Seen: the trunks beside the beam and the verge take a little light, visible
  side by side only (trunk crop 0.033 to 0.040); the Fiesta's rear (plate, livery, lit neutral) is back at main's
  level (0.00103 main, 0.00124 before the footprint, 0.00107 now); the Escort's plate keeps a red glow (R 27 of 255
  against main's 3) from the rear patch, the brake lamps' own spill, brakes on in that shot: a red lamp's colour
  carries its luminance in R alone (Y = 0.2126 R, so 70.6 units for 100 cd, 4.7 times the grey lamp's), so the
  energy table's 0.004 lux is photometric and the red channel takes 0.019 lux of it. Checked (2026-12-19) by
  replacing the plate's `lit()` output with known constants and reading the display against them: the plate's added
  scene light is 1.5-1.9e-4 over an albedo of 0.63 and `day_sun.w / pi` 0.016, i.e. 0.015-0.019 lux in R, and the
  Rust mirror gives 0.0188 lux in R at the plate with that frame's patch (rear patch 315 m2, 7.6 m behind, nothing
  from the headlight patches): shader and model agree. The glow reads strong because the night exposure lifts
  0.0002 to 25 of 255 (a 0.2 lux moonlit white face, 0.002, shows about 110); no red on the road behind (0.01-0.03 lux). The
  cabin without the old x40: RMSE 0.4-0.7 % against before, nothing visible (honest value invisible); with it the
  cage, pillars and dash forms show, lit through the roof (no shadowing). The cabin's `CABIN_LAMP_LIGHT` x40 is not
  energy-honest; it stays (decision).
- Tried for the beam's white look (2026-10-25) and dropped: pulling the meter toward the 97th percentile, and local
  exposure from 1.5 stops (halos, day highlights down). The road under the beam at 1 to 5 lux against ~50x dimmer
  moonlight is physical.
- Ours: a stage the lamps light (sun below +6 degrees, `relight::LAMPS_FROM`, dusk included) loads the car with
  its car-parts light options on (`car::load` with `LampParts`, 2026-11-05): the headlights'
  on-option, then each extra-lights/pod on-option merged over the model's `.ini`/`_settings.ini` in memory
  before any mesh is built, so visibility, lamp switches and points all use the merged files
  (`rsf::night_options`, `rsf::merge_night_options`; `notes/formats.md` "RSF cars"). By day, and for the six
  installed lights-on already, the installed parts stay. Tied on variants take the first by folder name (2026-11-05,
  user: "just take whatever"; six cars kept their installed parts: the quattros, Volvo 242, Celica ST185, TA64, 208
  Rally4), not yet seen on them. An
  extra only renumbering the headlights' pods (Fiesta Rally3 `extralights_on`) is left out.
- Ours: when the pod is worn is the player's (`--light-pod`, `car::LightPod`, 2026-12-25): `auto` as above; `on` by day
  too, its lamps out until the headlight key (`Headlights::at_start` keeps to the stage's light); `off` the headlights'
  option alone at night. `off` takes nothing off the model: lamps it has without an option stay, covered or unlit (the
  Audi quattro A2's, the Alpine's lower pair).
- Ours: a car with no kind 1 record that ever lights (a community car installed with headlights off: none, or all
  `Active = false` without their switch box, as 19 installed cars incl. the Escort Mk II, 2026-10-30) gets a beam per
  `Point_light_lf`/`rf` for the night light, in the colour of its "on" option's headlight record
  (`rsf::headlights_on`), else the retail 255, 255, 233. Points the car's `<car>.ini` lacks come from the "on"
  option's (`lights::with_headlight_points`, 2026-10-30): 9 of 108 installed cars had neither records nor points and lit
  nothing at night (GR Yaris Rally2, Fabia RS Rally2, Polo GTI R5, DS3 R5, Fiesta S2000 and R2, Grande Punto S2000,
  Kalina RC2, Mini WRC). The BMW M3 E36's option is named `Lights` (taken too; not rendered, its community pack is not
  installed here). The Fiesta Rally3 Evo has no `carparts/`: its `light_on/` beside the model is taken.
- Damage breaks the lamps through the damage pairs: the light block (handler `+0x3b24`) holds each kind's group at
  `+0x1c + 0x20 * (k - 1)`, lamp `i`'s works and glass at `+8i` and `+8i + 4`, so kind 1 (front) is the differential
  pair `+0x3b40` (`DmgCC30` 0x4ecc30), kind 3 (tail) the steering pair `+0x3b80` (`DmgCD30` 0x4ecd30), kind 4 (brake) the
  suspension pair `+0x3ba0` (`DmgCCB0` 0x4eccb0), kind 5 (reverse) the hub pair `+0x3bc0` (`DmgCDB0` 0x4ecdb0), kinds 2
  and 6 the driveshaft and brake-disc pairs (`DmgBB0` 0x4ecbb0, `DmgCE30` 0x4ece30); each clears its pair and sets its
  kind flag when its table fires (rbr-recomp `RBR_E35_DamageB.cpp`, `RBR_E36_CarLight.h`, `car-lights.md`). The master
  word (`+0xdc` = handler `+0x3c00`) falls in `EngineGate` 0x4ef680 and comes back in `CElectricalDamage::Vf04`
  (the service repair); no repair restores a pair, and `Reset` (`block_reset` 0x4f19b0) sets every word to 1. The six
  functors, the gate and the reset are ported (`rbr-physics` `car_body`), checked by the hybrid check (retired since) on every heap byte, so live play already darkens broken lamps (lit part, beam and light off; `lightglass_*`
  with the glass bit; no flares by decision): night Tanner Corolla fly-by and cockpit with a sidecar breaking the
  front-right lamp (the 0xd0d words the standalone sent on tanner-damage) against the whole one.
- Open: `RenderLights`' second visibility test. Only the fade loop of 0x100158b0 is reconstructed (rbr-recomp
  `HH_CarRender.cpp`, 10%); the test's vectors are unknown, and no flare is drawn anyway (user, 2026-10-31).
- Ours: the headlights' shadow map (`sun::LAMP`, `lamps.wgsl`) shades the beams beyond the stage (2026-10-27): rain,
  snow, dust and mist (`lamps_at`), each step of the beams' march and the wet-road glints (`lamp_glint`). Only with a
  drawn map (else a zero matrix reads lit): day and shadows-off frames byte-identical.
  41M start chase in fog cuts the air into shafts (mean diff 0.32, max 147/255); scene/particles/shafts within noise
  at 1440p (+0.06 ms at most).
- Foliage cards in the headlights' shadow keep half their light (`LAMP_THROUGH` in `night.wgsl`, as `sun_light` halves
  the sun's shadow on cut-outs; 2026-10-30): a tuft's opaque foot shadowed the next tuft's whole, a black bar under each
  tuft along the verges (41M 23:00 chase, Gabiria night chase). Night shots 0.7 to 2.4 % RMSE, day byte-identical.
- Rear lamps are capped by a soft knee on their summed light (2026-10-27): a brake lamp's 100 cd saturated red within
  a few metres under the night's exposure. Maps 450/369 fly-by 22:00-22:15 and 466 chase 23:00 show small lamps and
  a faint wash; headlights unchanged (map 126 night chase MAE 0.0004 to 0.0005).
- Wet-road lamp streaks at their real luminance (2026-11-05, `lamp_glint` in `night.wgsl`): the film's reflectance
  times the lamp's illuminance toward the road point (`beam`/`signal` of `CANDELA`) over the lobe's solid angle (pi
  times 0.2 rad in elevation and 0.2 times the view's sine, plus the lamp's 0.1 m over its distance, across), added in
  linear light; the rippled normal breaks it up. Replaced the fixed brightnesses: the 45O wet flyby's one clipped slab is
  two rippled streaks (clipped 6.6 to 5.4 % of the frame; road crop flicker mean 6.4 to 9.1, the ripples' edges), the
  chase's red haze under the tail lamps is gone (they shine little that steeply down); day wet and dry byte-identical.
- Stars are points (2026-11-16, user: "too big"; `starry` in `night.wgsl`): a Gaussian of 0.6 px spread
  (`STAR_PIXELS`, the pixel's size from the grid's screen derivatives) at the old peak brightness. Before, a disc a
  third of a 0.34-degree cell, 4 to 6 px across at 1080p, every star much alike. A star in 4% of the cells (was 6%; user, 2026-11-16: "a bit less stars"). No reference shot shows stars (401
  free frame before/after); all byte-identical.
- Stage lamps (ours, 2026-11-16; `stage_lamps.rs`, `stage_lamps_pass.rs`, `stage_lamps.wgsl`, `street_sum` in
  `night.wgsl`): the night stages bake their street lights as alpha-tested light sprites, drawn as white blobs. A
  sprite is a world-anchored draw with alpha ref, one texture, no shade or shadow, a name with GLO, SPOT, BULB, LIGHT,
  LAMP or FLARE, and a soft white alpha (texels with alpha 16 or more have luminance ≥0.8 and grey ≤0.12, 60% below 240,
  coverage ≤60%; this rejects clouds, fences, signs and smoke). Each triangle's lamp is at the texture's peak alpha,
  aimed at its alpha centre, or omni for a star. Lamps within 1 m merge. Their sprites (the game's painted beams) leave the stage
  meshes and are not drawn (user, 2026-11-16: only the real light). Each lamp shows as a bulb (`stage_lamps_pass`): a
  soft disc facing the eye, 0.15 m in radius times the lamp's scale, its radius down the axis, at 4000 cd/m2, fogged,
  at least 1.5 px across. It is drawn 0.5 m toward the eye so the housing does not cut it. The sprites' peak alpha is
  the quad's top edge against the housing, so a bulb from the texture was hidden or traced the beam. The 16 nearest lamps (`MAX_STREET`,
  fading out before the 17th) light every lit pipeline: 2000 cd times (sprite size / 8 m)², warm white, reach 90 m,
  a cone of the cosine's square root for an aimed lamp. They shine at night and by `relight.lamps` at dusk. Frames without stage
  lamps are byte-identical (the 34 other reference shots). Lamps found: 126 Sardian Night 137, 401 80, 466 138, 467 135,
  465 Odry snow II 100, 464 29, 141 27, 481 10. 125 Sardian (day) has no sprites. Night Sardian 1080p chase: scene
  1.92 to 2.20 ms, frame drawn 3.76 to 3.95 ms. Open: shadows from the stage lamps, the fire lights (`feu`).
  `examples/stage_lamps.rs MAPS STAGE...` lists a stage's lamps.
- Stage lamps in the wet (2026-11-16; `street_lamp` in `lamps.wgsl`, shared): the wet road mirrors the lamps on
  screen already (the reflections take the bulbs). `lamp_glint` adds every lamp as the car's, a 0.1 m bowl,
  at `STREET_GLINT` 0.12 and only on level film (normal y 0.8 to 0.95). At full strength and 0.4 m the overhead
  lamps' lobes made the near road a sheet whose bloom veiled the frame, and walls took streaks. Rain, mist and
  particles take the 8 lamps nearest the eye (`effects::AIR_STREET`, faded by the 9th) in `lamps_at`. Wet night
  Sardian needs the Custom weather (`--set settings.weather=bad --set settings.wetness=wet --set
  settings.clouds=heavy`): with the stage's own weather the road stays dry. Heavy rain, 1080p chase: rain 2.11 to
  2.66 ms (3.22 with 16 lamps and `pow`), scene 2.7 to 3.2-3.4 ms. Other reference shots byte-identical; the
  stage lamps start where the lamps' pipelines do (level above 0.01; below it golden Odry's dust took them).
- The car's lamps in the screen-space reflections (2026-11-23): the rays read the frame at most `REFLECTED_CAP` 256
  units (`hit_light` in `ssr.wgsl`; its levels capped as they are halved, `fs_blit_capped`). The lit lamp parts are
  drawn up to `LIGHT_CAP` 30000, and their image spread over the rays' lobe burnt the wet road white under the
  headlights: a flat slab with ragged edges (Luceram GC8 fly-by, 20:30 and 23:00). The streaks are `lamp_glint`'s,
  now at dusk too (`frame.dusk.w`, was night only). 256 keeps the stage bulbs (200 at night): Sardian wet night
  byte-identical. Day and dry reference shots byte-identical; golden Gabiria 19:00 one lamp pixel.
- The paint's screen-space reflections (ours, 2026-11-29, user: the bonnet's reflection "doesn't look good";
  `painted`, `PAINT_*` in `ssr.wgsl`, `paint_reflects`): by day in the bonnet and bumper views the car's body faces
  turned up (`PAINT_UP` 0.3) trace the coat's rays, and where they hit the frame takes the hit in place of the cube
  (`coat_mirrored`) at the coat's share as `shade_car` weighs it, the contact shading (`PAINT_CONTACT`) included; the
  misses keep the cube. Most of what the bonnet mirrors is on screen just above it: the road and the trunks ahead
  are now sharp where the cube's far field (mips 4 and 5) blurred them. Rays reach 5 km (the horizon's trees) and
  skip hits within 2.5 m (the body's own). Not the cockpit: some cars' dash and cage are body faces outside the
  interior set (the Clio Rally3's), whose rays met the view through the windscreen (purple noise, the cube's share
  taken off a darker face). The pass now exists with any car paint, so the dry chase and cockpit views pay its
  frame copy and draw the in-car glass after it (chase byte-identical; cockpit RMSE 0.5 % at most, the veil
  included). BMW M3 E36 bonnet, Chevron 7.7 h: screen reflections 1.4 ms at 1080p, 1.8 ms at 4K.
  One ray a pixel (2026-12-09, issue #14: an RX 6500 XT's bonnet view at 1080p paid 4 ms for the pass): the coat's
  lobe is ~0.3 degree, so its four rays met the same pixels; the one ray steps on through the lobe's sequence with the
  TAA's dither phase (`frame.enhance.w`), which gathers them. Dry Gabiria 131 bonnet at 3440x1440, RX 9060 XT: the pass
  4.28 to 1.65 ms, 63 to 78 fps; four day bonnet shots RMSE 0.13-0.27 % (a still sample: a stipple; the mirrored ray
  alone: sharper and blotchy, 0.7 %).
- Rain splashes on wet roads (2026-11-23, `splashes` in `water.wgsl`; the photos' "boiling" road): crowns up to
  1.2 cm in 7 cm cells, 4 a second, seen 40% of the time, drawn round on screen (standing), at least a pixel and
  fainter by the same share, white at 0.6 albedo in the road's light, half opaque; past two cells' reach their mean
  cover. Full wetness and rain only (dry, damp, snow, wet without rain byte-identical). 1080p rain Luceram GC8
  fly-by scene 2.47 to 2.66 ms (`--frames 120 --profile`). Lit as the rain is (no forward scatter toward a lamp).

## Damage visuals

`damage.rs`, `damage_parts.rs`, `dirt.rs`, `crack_decal.rs`. Inputs: CAR1's damage zones and PEV1's `CSigCarDamage` emits (the cracks) live, `--damage`/`--crack` by hand.

- Deformation (`damage.rs`, bit for bit with the original, `tests/damage_data.rs`): per subtype-3 panel over the 64
  zone lists; normals kept; vertex alpha is the scrape amount. Interior panels without a morph follow their twin
  (ours).
- Cracks (`damage.rs` `Cracks`): code 3 the front window, code 4 a side window or (index 4) both rear halves; slot
  limits 2, 1, 1, 1, 1, 2. The texture is ours, a generated decal at `WS_Broken.dds`'s star positions.
- Detached parts: moved rigidly by the `DET1` body pose (ours; the game's motion after `OnDetachFromParent` is
  untraced). The side doors hang on their hinge while attached: the live process sends their hinge angles
  (`DOR1`, the hinged bodies' +0x3FC), and the viewer turns each door mesh about the exterior door's node
  translation by the angle over the rest angle (`coords::door_swing`, mirrored right, `MeshDamage::hinge`); at
  the rest angle an attached door draws as before, and a detached door leaves `DOR1` for its `DET1` body (whose
  first placement is the hung one, so there is no one-step pop). Hinge pivots sit at every retail car's door
  front-outer edge (`tests/car_data.rs`); the swing matches the body's world rotation for a hung door. No
  natural door detach found yet (the door functor tables want a ~9000-magnitude door-panel impact; the best
  observed crash gave 8814 on a front table), so a hung or detached door still wants a before/after capture.
- Body dirt by the car's shape (ours, 2026-12-23; `car_dirt.wgsl` `body_dirt`, `dirt::body`, `dirt::Wheels`): no car's
  `Dirt` or `TireDirt` map is read (of 114 RSF cars 108 paint one, covering 1 to 30 % on average, 36 have an empty
  `TireDirt`; AC imports have none). Exposure from the place and normal on the car at rest, about the wheels' places:
  arches, sills, behind each axle and the tail most, the nose less, bonnet and roof little. A front moves up the exposure
  with `Look::body` (`BODY_FILL`: half after about a minute of gravel, nearly full in four; the game's level is full in
  ten seconds). Dust soft, mud in spots, snow in lumps. Outside `e_` parts, `CarTextureNoDirt` trim too; not lamps,
  glass or what is inside. A part that moves on its own keeps its dirt. `CarPaint` with no `Dirt` map is no longer a
  lamp's lens (`car::shading::role`).
  Cost 0.08 ms of the lit pass with the car large in a 1080p frame.
- Dirt (`dirt.rs`): each tyre payload adds `mass * 1e-5`, capped 0.9, the wheels' and panes' level. 1.02's `CarPaint`
  lerps by the `Dirt` map. Ours: the colour, side and rear glass grime (at most 55 %, the wet mud keeping
  40 % of the reflection).
- Dirt by surface (ours, `dirt::CarDirt::look`): the level from the mud and snow thrown, 0.3 of the water and 0.01 of
  the rest, so dry tarmac stays near clean (0.1 still filled a car to 0.79 in 98 s of clean tarmac, 2026-10-28);
  colour from the stage's dust (dry) to the game's mud tinted by it (wet, keeping 35% of the reflection) to packed
  snow by the snow's share; none on the cabin's interior set (with `cabin`). Cost within noise (9.06 vs 9.05 ms); additions off byte for byte (2026-10-27).
- Wheel and mud flap spatter (ours, `dirt::spatter`): parts named `e_wheel*` and `e_mudflap*` take the dirt colour as
  a film plus spots by the level. No brake dust: the rim is in the wheel's mesh.

## Flowing water

The river and pool (`stage::water`, `water.wgsl`) use a generated slope map at three scales. Averaging the
stage's scroll in metres per second across coincident vertices and limiting drift between blends removes the
triangle seams visible in the Playground ford. Wave spectrum, speed cap, drift, shelter and colours are guesses.
High reflections with TAA alternate pairs of water rays (`ssr.wgsl`). Playground Golf chase in the ford,
RX 9060 XT, 1080p Ultra, 45-frame GPU medians with entry spray in both views, blended draws 0.21 to 0.19 ms,
high screen reflections 1.88 to 1.28 ms with TAA and 1.89 to 2.12 ms without it.

Fine ripples and screen reflections fade together from 12 to 30 m per pixel. Beyond that only the broad
current moves (two slope samples instead of six), reflecting the sky and banks. Distances, distant roughness
and sky share are guesses. `renderer::reflection` groups whole water triangles by centre in guessed 8 m cells.
With no nearby patch in view, other reflector or active glass lens, the scene skips the reflection pyramids,
trace and copy. Playground ford, RX 9060 XT, 1080p Ultra, High reflections with TAA, 45-frame GPU medians
at 46 m overhead, blended draws 0.192 to 0.133 ms and screen reflections 0.944 to 0.001 ms.

## Particles

Water entry (ours, `wheel_spray/rivers`, `wheel_spray/sheets`, `effects/sheets.wgsl`). The front tyres throw
curling sections and drops by speed and depth. The depth comes from the puddle map or the flowing water mesh
above the contact. Playground 0.50's ford gives dry tarmac (37) at the bed despite the source's water (157).
The renderer reads the drawn surface even in dry weather and leaves the physics alone. Lift, breakup, spray share
and maximum wading depth are guesses. Playground Golf chase in the ford, RX 9060 XT, 1080p Ultra TAA, high
reflections, 45-frame GPU median for particles and rain 0.02 to 0.49 ms.

Snow clumps (ours, `wheel_spray/clumps`, `effects/clumps`). On loose snow the tyres throw up to 192 tumbling
clumps among the existing powder. Their speed follows the car and wheelspin, with gravity after launch. Rates,
launch speeds, sizes, spin and appearance are guesses. Komarov Snow, Golf rear three-quarter, 1080p Ultra TAA,
RX 9060 XT, 35-frame GPU medians for particles and rain 0.24 to 0.25 ms.

`particles/` throws our built-in pools (`builtin.rs`), sprites drawn in code. `--no-particles`.

Wind-blown snow (`effects/spindrift`) follows the falling snow's wind on snow stages without rain. Each 1.45 m
cell caches five snow heights along the wind and two across to follow the grade. One draw moves powder along
visible paths. Gusts fade in from 52 to 28 m, before the nearer grains appear. Reach, speed, shape, lift and
density are guesses. RX 9060 XT, 1080p Ultra TAA, 45-frame GPU medians for particles and rain with clumps in
both views. Komarov Snow Golf bonnet 0.01 to 0.17 ms, chase 0.29 to 0.41 ms, Peklo GC8 bonnet 0.01 to 0.08 ms.

The payload and cadence follow 1.02 (`particles/*.rs` cite it; `E82F_BlkD0::Emit` 0x5ddba0 emits `rate * frame
dt` a payload, we use 1/60 s). The payload layout is in `rbr_recording::particles` (wheel, edges, velocity, rubber,
smoke, mass, depth, dirt, splash, surfaces, blend, contact). Ours: the step, sparks (1.02 throws none), no 3D
stones. The water entry sheets above follow the front tyres.
- The emitter's "camera speed modulation factor" (+0x180) scales the car's horizontal velocity, not the camera's:
  `CamHandler` 0x5d8600 on `CSigCarGeneralState` stores k (vx, vy, 0), `GenVel` 0x5d91fb adds it to each new particle.
  Only the weather's one-particle file emitters set it (-0.6, `g_rain*`, `g_snow2/3`); we don't run them, so nothing
  to port. `weather::Fall` (their fall height, forward distance, car velocity flag) is parsed but unused.

Wheel spray (`particles/wheel_spray/`, ours): in place of the tyre handlers, fake smoke, splash
and wave, dust and water only (no stones, user decision 2026-10-20); dust, powder, mist, drops and splash by
surface, wetness, slip, speed and standing water. The splash payload +0x98 stayed 0 in every drive, so 1.02's own
splash never shows on a wet stage.
- Dust light and count (2026-10-27, `fs_soft` in `effects.wgsl`): by day the soft particles take the stage's light,
  not the game's ambient through their tone curve, which left dust darker than the road it came off (64_E heavy fog
  06:45: dust 61,49,35 against road 77,60,52); half the dust (60/s a wheel) looks the same and costs less (64_O fog
  fly-by 1080p particles 5.76 to 4.11 ms). Night unchanged; additions off byte for byte.
- Dust settles, mud does not mist (2026-10-27): dust no longer rises; shallow gravel and sprinkled tarmac throw
  less; wet gravel, dirt and grass throw a quarter of a hard road's mist (e.g. 450's `Dirt_Hard_Wet` corner cut
  beside dry tarmac threw a wet road's plume).
- Snow powder (2026-10-27): was alive but unseen (white on snow); now 70/s a wheel, 0.8 to 7 m, 3.5 s (45/s too
  thin). Particles pass +0.9 ms at 1080p (208 Sturec chase; Escort similar).
- Wet spray (2026-10-28): fully wet ground has pools of its own (the old `Mist` stays the damp haze, so dry
  weather's damp gravel is byte-identical). Effects pass 1080p: Arbroz chase 0.87 to 1.13 ms (Sipirkakim within
  noise).
- Wet spray sheet (2026-10-28): the road's mist was an opaque white wall; alphas and streaks thinned. 450's
  wet-surface corner in dry weather changes too.
- Mud plume (2026-10-28): `MudMist` lumpy and low, born at the contact patch. Effects pass Arbroz 1.09, gc8
  0.62 ms.
- Wet spray round 2 (2026-10-28; test frames stage 21 chase/fly-by `--at 5600`/`5700`): `MudDrops` are dark clods
  thrown back and out keeping most of the car's speed; `Splash` is a sheet with a white `SplashMist`; `WetMist`
  hangs. Dry, damp, dust and powder byte-identical. Effects pass 1080p: 41O chase 1.18 to 0.98 ms (52O within
  noise).
- Wet spray look (2026-10-28): the road's plume uses a holed sprite (`sprites::WISP`), fewer and denser, starting at
  the tyre. Effects pass 1080p: Luceram fly-by 2.28 to 1.63 ms (cockpit similar). Dry, dust, powder, snow and night
  byte-identical; damp shots change where wheels cross wet patches (spray keys on the surface's wetness, not the
  weather), by decision the same as in the rain (Gabiria damp chase: 129 of 2247 wheel frames on wet tarmac).
- Dust plume (2026-10-28, `sprites::DUST`, `fs_soft`): dry dust is its own sprite with a sunlit rim and a
  self-shadowed core, young dust dark tan thinning with age; rate 120 (was 60), damp ground an eighth of dry. New
  `Debris` pool: streaked dark stones off the tread. Rain, fog, snow shots and 580's chase RMSE 0; dry gravel shots
  change by design.
- Dust plume round 2 (2026-10-28): fewer, crisper puffs (`DUST_RATE` 120 to 40). Wet shots RMSE 0.
- Dust close up (2026-10-29; chase views read as opaque white cotton balls in shade): within 3 to 9 m of the eye a
  puff gets no outline of its own (radial falloff times the blurred sprite's lumps, peak 0.5), cut into wisps at the
  edge (golden Odry chase dust wholly in shade: luma 135-185 against the lit road's 100-120, now about 125-145).
  gab-lit RMSE 0.003, day Gabiria 0.0004; additions off byte-identical. The tan blocks in the fog Odry chase are the
  game's own stones, as on main.
- Dust sun shafts (2026-10-29, `dust_sun_reach` in `effects.wgsl`): a puff takes the sun's visibility averaged over
  its depth, so tree shadows print as soft shafts (fog 532 fly-by RMSE 0.022, fog Odry chase 0.028, Sipirkakim
  0.007, day Gabiria and 621 fly-by 0); other particles keep `sun_reach`. Effects pass in the 532 fly-by 2.6 to
  3.7 ms. Tried and dropped: peak alpha 0.9/0.55 to 0.7/0.4 (thinned gab-lit's and Odry's); `DUST_SUN` 2.2 to 1.6
  and a 0.75 far veil (dimmed gab-lit's far more than the 532 plume, so it stays a bright tan body).
- Dust shadow taps (2026-11-11, `dust_sun_reach`): 28 taps evenly along the view ray through the puff, each off it
  by a point of a 2.5-texel spiral disc, in the second cascade at the finest (2.5 to 5 cm texels; its own where
  that one does not hold the point). Before, seven places along the ray with four taps 2.5 texels apart, in the
  first cascade's 1 cm texels: a canopy's flecks printed on the dust as a grid of blocks (Odry chase, Comb I
  fly-by; particles drawn after the resolve, so the frame showed it as the shot did). Particles pass, 1080p ultra:
  Odry chase 0.33 to 0.28 ms, Comb I fly-by 1.98 to 1.77 ms. Tried and dropped: the four taps turned by a golden
  angle a place (speckle), the same in the second cascade (spots a tap's spacing apart, the shafts gone).
- Dust meets the road softly (2026-11-19, `fs_soft`): a puff fades over its back half's depth (its radius at the
  middle) and, over level ground facing up below its middle (normal from the stage point's derivatives, `DUST_LEVEL`,
  not across outlines), over half its radius in height, which a low ray spans over up to 6 radii. Before, a 0.6-radius
  fade along the ray was a pixel or two at a low camera, so each puff's sprite plane cut a level line: a staircase
  under the Sipirkakim fly-by plume. RMSE Sipirkakim 0.014, Odry chase 0.012, Gabiria fly-by 0.007, 532 chase 0.002,
  snow Pian 0. Tried and dropped: a floor of half the puff's screen radius from `fwidth(gap)` (2x2 blocks and thin
  dust on the tyres, whose steep surfaces read as ground); `abs` of the normal's height (tyre undersides read level).
- No spray in the cabin (2026-11-01, `fs_soft`): in the in-car views the soft particles fade inside the cabin reach
  (2 to 2.5 m from the eye) as the rain does; the wheels' spray showed through the GC8's footwell gaps (52 rain
  cockpit `--at 4500` now matches `--no-particles` there). Rain chase byte-identical. The eye sphere is now the
  cabin mask (2026-11-05, below).
- Dust colour from the stage's road (2026-11-01, `wheel_spray::dust::of_stage`; was a colour by the `PS_*.ini`
  region name, ours, neutral grey on 29 of 52 readable community variants and all MontBlanc and Arctic ones): the
  area-weighted linear mean of the drawn ground (textures, texture 1's blend, vertex tint) within 3 m of the driveline
  on gravel, dirt or rough collision, green triangles left out (community verges marked loose under grass); luma kept within
  0.55-0.75 (stages 417's and 176's O textures carry their light, a third darker than M; wet textures half), no bluer
  than red (Gabiria's blue-grey verges); neutral under 5% loose road (tarmac, snow). Also tints the car's dirt.
  Retail measures pale cream in Australia (0.78,0.75,0.70; 1.02's own dust class 0.95,0.91,0.79, not our old red),
  grey-brown in Britain, grey in Japan, red-brown to tan in the USA. Scan over 86 retail and 52 community variants,
  checked against top-down renders of each road. Load +80 ms at most (621, 580). 34 shots: 12 change by 0.1% RMSE or
  more (dusty chases and fly-bys, day Gabiria fly-by 1.3%), snow, tarmac cockpits and night byte-identical or nearly.
- Spin dust live (2026-11-02, `particles::slip_of_mass`): the spray's slip took the payload's rubber, a slip speed in
  playback's payloads but 0 to 1 in the game's, so spinning and sliding threw no extra dust live or in replays
  (El Condor: rubber at most 0.001 while the mass reached 50 sliding). The game's payloads now take the slip from the
  mass flow (`SLIP_MASS` read backwards); the reference shots build their payloads from the poses and keep the rubber.
- Spray from the seat (2026-11-05). Diagnosis: the in-car views showed almost no own spray because none reached
  their frustum, not because a view rule erased it (cockpit frames byte-identical with the cabin fade, `DUST_CLOSE`
  and the wisp near fade off; bumper frames byte-identical with `--no-particles`, on gravel slides, hard braking,
  wet and snow). Spray leaves the wheels inside the body's box and drag takes it behind the eye within 0.3 s.
  Changes: `particles::cabin::CabinMask` (body box below the belt, eye − 0.25 m, from 0.5 m under the floor; room
  box above it from 0.8 m ahead of the eye; 0.15 m soft edge; model frame from `car.bounds()` and the cockpit eye)
  replaces the eye sphere in `fs_soft`, so spray outside the doors shows and the 52 GC8 footwell gaps stay clean.
  Front-wheel pools from the patch's sideways slide (`front::slide`, 0.8-4 m/s): `Kick` dust and `Fling` stones
  thrown out the slide's way, `Flurry` snow powder (also ploughed in snow); a plume from standing water (next
  bullet). The air about the car lags its speed by `front::WAKE_LAG` 0.8 s, so a braking car's dust, haze
  and powder roll past it (`front::carried`). The front pools draw from their own `Rng` (`Simulation::emit_drawing`)
  so the other pools stay byte-identical. Recorded drives seldom slide their fronts, so the side throws show mostly
  in live play. Additions off byte-identical; effects pass 1080p cockpit, wet and dusty, within noise (0.3-0.4 ms
  either way). Shots: snow Sturec 208 chase 0.027 and Peklo Yaris
  chase 0.016 (braking powder), dusty chases and fly-bys 0.001-0.009; 13 byte-identical.
- Puddle plume and splats (2026-11-05; the first version's streaked `drop` sheet over the bonnet read as an old
  game's thin lines): a front tyre in standing water throws `Bow` clumps (`PUFF`, translucent muddy grey, 0.6 s,
  0.3 to 1.3 m) and `BowMist` (`WISP`, 0.9 s, 0.4 to 1.8 m), mostly out and up at the front corner, a quarter in
  over the bonnet, keeping 0.9-0.98 of the car's speed so the air takes them back past the wing. Gated on the
  standing water from 0.15 to 0.6 (`BOW_WATER`: the wet ruts' 0.08 film under `--enhance wet` throws none), and
  thrown at once on running in (`BOW_BURST` 80 by how much deeper it got: the puddles on 54O are crossed in about
  10 frames). Glass hook: `Thrown::bow`, splats a frame (6 a second at full depth and speed, 3 on running in), from
  `WheelSpray::feed` through `dirt::Spray` to `Glass::splat`: a 3-6 mm drop low on the glass with 3-7 raindrops
  round it within 4 cm, skidding and running and wiped as rain; the paint's grime ignores it. Effects pass 1080p
  cockpit at the 54O puddle (`--at 10800`, wet heavy): 0.46 to 0.70 ms; off the puddles within 0.05 ms. Captures
  `/tmp/cockpit-spray/wet2/`. Shots against the first version: rain Luceram GC8 cockpit RMSE 0.025 and fly-by
  0.023 (streaks gone, the plume at the corner), night Luceram 131 cockpit 0.014, fog Luceram GC8 chase 0.007, two
  under 0.001, 30 byte-identical; 52 rain cockpit `--at 4500` footwells clean. The wiper angle that differed
  between some builds in `--enhance all` cockpit frames is not the auto schedule (54O `--at 10803`: same frame,
  Continuous, 629 mud specks, phase 0.947 in both; adding a log line flipped it): build-dependent, not chased.
- Wet spray without streaks (2026-11-05): `Drops` and `Splash` are soft `PUFF` clumps of the water's grey (0.32 and
  0.25 alpha, growing 0.08 to 0.5 and 0.05 to 0.35 m), `MudDrops` small dark `STONE` clods without a trail; rates,
  lives, fall and drag as before, so the plumes keep their shape and every pool its draws. Effects pass 1080p within
  0.1 ms (54O wet chase 0.59 to 0.60, Luceram rain fly-by 1.51 to 1.58). Shots against the plume version: rain
  Luceram GC8 fly-by RMSE 0.010, fog Luceram chase 0.008, rain Sipirkakim chase 0.008, day Gabiria M3 fly-by 0.006
  (damp patches' clods), golden Gabiria chase 0.004, two under 0.001, 29 byte-identical. Captures
  `/tmp/cockpit-spray/wet3/`.
- Spray off wet tarmac's film (2026-11-23; was a near-opaque white bank out of the sides, bow puffs over the bonnet
  and a low grey trail): the film's standing water (`FILM_WATER` 0.5) drives the side splashes, `Bow` and the bursts
  at `FILM_SPLASH` 0.2 of it (0.1, under `BOW_WATER`'s 0.15, so no bow; the sound keeps the full value). Found by
  zeroing pools one at a time: `SplashMist` was the side bank, `WetMist` the trail. `WetMist` rises behind the
  tyre (up 0.6 to 2.3 squared, growing 0.8 to 3.4 m, 2.4 s, rise 0.5) in a near white the stage light greys
  (`wet_mist` 0.86, young 0.94 to 0.9; `water` 0.5 to 0.72). Shots: fog Luceram GC8 chase RMSE 0.054, rain Luceram
  fly-by 0.031 and cockpit 0.028, night Luceram 131 cockpit 0.012, day Gabiria M3 fly-by 0.003 (damp patches),
  three under 0.001, 29 byte-identical. Particles pass, Luceram rain chase 1080p: 1.79 to 1.11 ms.
Soft-particle cost (2026-10-26, RX 9060 XT): the effects pass is fill-bound (Sipirkakim II `--at 15000`: 926
quads, ~400 screens of coverage, 35 ms at 1440p, nearly all `fs_soft`; GPU clocks bimodal). Fixes, frames within
2/255 of before (lamps' code out of the day's pipeline, fragments under 1/1000 alpha discarded, depth after the
erosion test). Medians of 3 interleaved runs, 1440p: dusty chase 59.7 to 16.1 ms (4K 137 to 39); wet heavy rain
cockpit 68 to 15, Falstone bumper 18.7 to 3.7. Rain streaks and mist cost under 1 ms of that.
`--frames` is steady state: particles built once, not per frame (the drawn-only frame's long 'encoding' is the CPU
waiting for the GPU).
Wet mist (2026-10-26): it had never shown (edge erosion ate the 0.28-alpha mist). Now a wisp (grey-white 0.32
alpha, 2.5 s, up to 3.4 m wide, 120/s a wheel at 28 m/s). Damp: a `Haze` pool at a third of the rate, 1.2 s, no
drops. Additions off unchanged; wet chase within noise of main.

Half-size particles (2026-11-05, `particle_target.rs`): on frames 1800 lines tall or more (4K), the rain's mist and
the soft billboards are drawn at half the width and height, over the depth reduced to its nearest of each 2x2, into
a target holding their light and the frame's transmittance (alpha `Zero, OneMinusSrcAlpha`), each laid over the
frame in its turn (mist, then the full-size streaks and waves, then the billboards, as before) by a depth-weighted
bilinear upsample (`DEPTH_TOLERANCE` 0.05); only the screen rectangle the billboards' corners cover was reduced, drawn (until 2026-12-02: the GPU particles take the whole frame, no measurable cost at 4K)
and laid, and the composite discards pixels no particle reached. Diagnosis (user's perf log, Loch Ard 127_N wet
chase, quattro, 4K, RX 9060 XT radv): the steady ~0.9 ms was mostly the fullscreen mist (1.1 ms at 4K, half of it
its lamps' light; the streaks 0.1 ms), the 5-9 ms spikes the puddle plume and spray puffs near the eye. 4K medians of
3 interleaved offscreen runs (`--frames 60`, steady frames), "particles, rain" mean before -> after: Loch Ard 127
light rain chase `--at 6750` 2.43 -> 1.24 ms, bench (Gabiria heavy rain 131 cockpit `--at 5821`) 2.25 -> 1.23,
dry dusty Odry 462 chase `--at 6053` 1.17 -> 0.51, Helette 580 dry chase 0.01 -> 0.03; scene unchanged. The user's
replay of that drive (`viewer --replay ... --video --perf-log`, game 0-50 s, 30 fps), mean / p99 / max: chase
1.65 / 2.96 / 3.43 -> 1.02 / 1.42 / 1.56 ms; cockpit 1.37 / 5.20 / 8.47 -> 0.93 / 1.92 / 2.84. Looks: 11 rain,
spray, dust, snow and grass shots at 4K RMSE 0 to 0.0062 (the mist at foliage edges against the sky); 8 consecutive
frames of the rain fly-by and the Odry dust chase without flicker (frame-to-frame RMSE the same as before); 1080p and
1440p unchanged (byte-identical shots). Tried and dropped: a full-size mist with only the billboards halved (0.55 ms
more on Loch Ard). In rain the mist's layer is drawn before the temporal resolve, which lays it over the frame it
writes and not over the history (`fs_taa_mist`, `particle_layer.wgsl`; 2026-11-06): its own pass over the whole frame
cost 0.45 ms at 4K. Loch Ard / bench "particles, rain" 1.23 / 1.24 -> 0.88 / 0.89 ms, taa +0.04 / +0.03 (the
layer's "nothing reached" test kept per tap: tested on the blended result instead, the billboards' composite cost
0.09 ms more); rain shots RMSE 0.0004-0.0006 (1/255 rounding noise on 7% of the pixels: the frame no longer passes
through a half float between the resolve and the mist).

Built-in particles are the only particles (2026-12-02, phase 6b; user decision: the retail path and `--enhance particles` are gone). Nothing reads `Maps/PS_*.ini`, `Textures/particles.dat`, `Misc/particletextures.ini` or `Tracks.ini`'s `Particles`; `rbr_formats::pss` and its tests are deleted, as are the 1.02 tyre handlers (stones, handler smoke, file waves), the car-bank sprites and the launcher's "Rain, snow and particles" switch (an old saved `particles =` key is ignored). `Particles::load`/`Drawn::load` build `particles/builtin.rs`'s authored set (constants ours; emitted on the CPU, moved and drawn on the GPU since 2026-12-02, below): pools for dust, stones, exhaust, chimney smoke, debris, leaves and twigs, splash, puddle sheets, rain, snow, bow and wet mist, the measured stage dust and road wetness colours, a general skid record (tarmac/gravel on slip, snow always, twin-band procedural texture) and the thin `RAIN` look. The GPU rain, snow and rings (`Effects`) and the car's dirt are always on. Kept from the review: the fainter, larger exhaust puff, rising chimney smoke (weight 10 against the pools' air friction 10, on the billow sprite), bush-strike leaves and twigs (`Damping`, every material below 255, `(penetration + add) * scale`; the autopilot drives hit no bush, so no image), the dust colour from the stage's road. `--no-particles` stays: `scripts/render-shots.py` `cockpit-clean` uses it.

Rim sparks (ours, 2026-12-18, `particles/car.rs` `CarEffects::rim`): a flat tyre's rim carrying load on tarmac throws sparks from the contact point on the same pool and look as the impact sparks (`g_car_sparks_emitter`, 400 slots since 2026-12-18, was 160; the look moved from the `STONE` sprite to `DROP`: `STONE` is capped on screen to 0.27 % of the distance, so sparks of 1-4 cm, the impact's too, were sub-pixel and never seen), continuously: `900/s x min(load / 2 kN, 1) x smoothstep(1..20 m/s of ground speed)`, thrown 10 cm above the contact with 0.3 of the contact's velocity, 3 m/s backwards along the ground and 4 m/s of scatter (lower sparks drown in the soft-particle ground fade and the car's body), none on gravel, dirt, snow, grass or water. The input is PEV1's kind 7 (`rbr_recording::particles::RimGrind`: wheel, surface, load, point, velocity; the physical car's alone, `notes/physical-damage.md` Phase 4); the live step has no tyre payloads for the physical car, so `Particles::follow` takes the rim events from a live step whose payloads it drops, and `frame` throws them over the frame's time.

Impact dust puffs removed (2026-12-16, user decision): `g_debris_smoke_emitter` (up to 30 puffs an impact, 200 held, 1.6-1.7 m) is no longer built; impacts still throw the debris chunks and sparks. About the eye its puffs covered the screen many layers deep: 3440x1440 replays, "particles, rain" p99 7.6 ms (Helette 580, 911 into a post) and 25 ms (track 1162913, a roll, Golf pushed back), with little or nothing visible (the roll's frames identical without them). Measured on those spikes: the particles' lighting (fog march, sun shadow, lamps) costs nothing there; the noise about a third; the quads' raster alone 3-7 ms.

GPU particles (2026-12-02, phase 6b; after Thomas, GDC 2014; `particles/compute.rs`, `particles_sim.wgsl`). Design:
the CPU keeps the pools, the emitters and every birth's random draws (`sim.rs`: same generators, same order, so the
same particles as the CPU sim); each pool is a ring of `max` slots in one GPU buffer (a birth takes the ring's next
slot, the oldest once full; two births into a slot between steps keep the later). `Simulation::take` hands the
frame's births (each tagged with the step it precedes), the steps (dt, wind, slot range: all, or one pool's for the
chimney warm-up), the pool table (motion and look, `PoolGpu`) and whether any may live (the longest life left, no
readback). One `simulate` dispatch takes each slot through all the queued steps (its births found by bisection in
the births sorted by slot), the motion as the CPU had it: drag, acceleration, wind, landing or dying at the floor
height given at birth (no depth-buffer collision: the CPU sim had none). Per view `build` writes each slot's billboard
and a key (inverted distance bits, then slot), a bitonic sort (512-blocks in workgroup memory, longer distances over
the buffer) orders them far first, and the flat and soft pipelines draw them indirectly (`order[i]`'s slot). Runs
in the uploads' submission, before the mirrors (a submission of its own cost 2.7 ms of CPU encoding at 4K). The CPU
sim, its billboards and sort, and the reduced target's billboard rectangle are gone. Measured (RX 9060 XT): 9
particle shots at 1080p RMSE at most 4.2e-5 against the CPU sim (Luceram rain fly-by; the rest under 7e-6), two 4K
shots 5e-6, runs byte-identical; GPU tests read back the sorted billboards. Falstone wet fly-by (`--sequence 30
--sequence-step 12`, ~860 alive): particle CPU per frame 182 to 74 us (median). GPU: build and sort 0.13 ms a frame
(1080p and 4K alike), the motion about 0.4 us a step (a warm-up's 572 steps 0.25 ms); 4K drawn-only frame (Odry dust
chase) 11.74 to 11.87 ms, "particles, rain" unchanged (0.64).

## Windscreen and wipers

Cost (2026-11-06, 450 heavy rain cockpit, 4K, RX 9060 XT; by leaving kinds out): the film's cells about 1.8 ms (the
beads 0.94, their fine layer 0.5, a lens each costing nothing more; the blade's ridge 0.2, the wipe lookup 0.16; raster
and blend 0.15), the pane's cells 0.8, the drops and ribbons nothing. Shading the sheet's view only where it covers
anything: no gain. The beads' cost is their squares' lookups, not their lenses. The film and the panes' cells have
their own pipelines (`fs_film`, `fs_pane`, `gpu::PIPELINES`): RADV stats put the one shader at 60 VGPRs (24 waves), now
the film 60, the panes and the rest 48 (32 waves); no measurable time gain alone. Tried and dropped: the fine beads
left out at 4K (-0.43 / -0.29 ms; the glass reads much drier); the film drawn at half size at 4K under `Detail::High`
(2026-11-06 to 11-26, -0.88 ms then; after the Standard film below only -0.29 ms for softer beads, removed by the
user's decision 2026-11-26: the detail no longer touches the glass).

Standard film (2026-11-26, 450 heavy rain cockpit, 4K, RX 9060 XT, "particles, glass, rain", full-size film): 2.62 to 1.58
ms in two steps, the picture the same. (1) The beads' squares are made once a frame (`bead_squares` compute in
`glass.wgsl`, `Pass::set_tables`/`make_squares`): per pane and layer a table of the lattice squares the pane's cells
reach (`lattice_squares`), each holding its bead's hash (with the stroke that last wiped its middle), that stroke's
number and age, and its patch's share; `bead_layer` reads the 2 x 2 squares' entries and keeps the pixel's `bead_share`
and lens. 2.62 to 1.98 ms, 4K shot byte-identical. (2) The waves' slope, the blotch and the outside's mottle (position
only) baked once into a 16-texel-a-cell rgba16f texture (`bake_statics`, `film_statics`): 1.98 to 1.58 ms, 4K RMSE
0.08 of 255 (largest difference 7, 3 px in a million over 2).

Simulated windscreen water (ours, 2026-11-26, `glass/sim.rs`, `sim.wgsl`, `sim_draw.wgsl`; the only windscreen
water since 2026-11-26, user's decision: cheaper than the Standard film and its look preferred; the Windscreen effects
setting that chose between them for a day is gone, the side windows keep the film's beads): the windscreen's fine water is a GPU simulation instead of the film's procedural beads (the
sheet, the blade's ridge, the CPU drops, side windows stay as they are). 65536 bead slots (centre, radius, velocity) in
the glass's chart; a grid of 1.5 mm cells (largest bead per cell, `atomicMax`) finds touching beads. Fixed 1/120 s
substeps from the glass's steps (`sim::Queue`, time carried, spawns seeded by the substep number; the 8 s warm-up is
~960 substeps in the first frame), 7 compute passes each: integrate (the model's pin, grip patches, airflow and felt
gravity; the blades push beads to their leading edge; a runner sheds small beads), find the beater that touches,
merge by volume (integer atomics, so order-free), apply, rain and shed spawns by hash claim. Drawn as `lens` quads
(`vs_bead`) between the film and the drops, placed by the film's corners. Running CPU drops cut the beads on their
path. Cost against Standard (2026-11-26, RX 9060 XT, "particles, glass, rain", which holds the compute; two runs each
within 0.01 ms, heavy rain cockpits): Luceram GC8 1080p 0.48 / 0.45, 1440p 0.77 / 0.71, 4K 1.59 / 1.46 ms; Luceram GR
Yaris 0.44 / 0.40, 0.69 / 0.63, 1.43 / 1.30; Sipirkakim GC8 0.52 / 0.49, 0.81 / 0.76, 1.71 / 1.58. Two 1080p runs
byte-identical; Standard's shots unchanged by it. User 2026-11-26: its sparser beads read better than Standard's. Open: bead size and rate tuned by eye, no film-sheet coupling to the beads, no wet trails
behind simulated runners.
Catch-up in parts (2026-12-03, `sim::SUBMITTED_STEPS`): of a frame's substeps past 120 (the first frame after a seek
holds `MOST_STEPS`, 1100) the earlier go ahead in submissions of 120 of their own, the last 120 at most stay in the
frame's encoder. In one submission the 1100 ran 2.4 s
(dry, no beads) in the first frame of `fog-crequy-saxo-chase` (then with the Yaris; AC Crequy: its load fills the 16 GB VRAM and leaves
about 1.5 GB of the viewer's buffers in GTT, likely why it is that slow there), past amdgpu's 2 s ring timeout: the GPU reset, then wgpu's "probe frames buffer
invalid" panic in the probe bake after it (11 of 13 runs). Found with `RBR_PROFILE=wait` marks printed as they
finished, a `RADV_DEBUG=hang` dump's last pipeline was `sim.wgsl`'s `create`. Frames with 120 or
fewer substeps are recorded as before; shots byte-identical. Splitting the frame's encoder there instead changed
`golden-532-fiesta-chase`'s light (RMSE 0.10): the shadow thread's cascades are submitted ahead of the scene's
encoder, so the split's early part drew with the previous frame's sun cascades (submitting the shadows first made the
split byte-identical; no readback is involved, `SkyTables::day` and the other mid-frame maps submit their copies first).

`glass/`, ours (`glass/model.rs` documents the chart, inputs and wiper schedule: 1.3823/1.3195 rad, 0.4 s each way,
`--wipers`, key I, which names the new position on the HUD for 2 s). A new schedule waits for the sweep under way to
end and starts from the park (`Schedule`; #32: frames skip the instant a continuous sweep is parked). Drops are
lenses over the resolved frame; a wet film blurs it. Camera dirt on outside views is not ported.
- The sound reads the glass after each frame (`crate::sound::glass`, 2026-11-05): the blades' phase and strokes, the
  film and drops under their sweep, and the splats (`Glass::splatted`, taken by `Drawn::take_splats`; nothing in the
  glass reads it). `notes/sound.md`, Exhaust and car effects.
- Look (ours): mud specks are opaque (the HDR sky through a 5 % gap read as grey); with `cabin`, seen from inside, a speck's thin rim lets
  3 to 45 % of the light behind through in the mud's hue, its core dark (2026-10-27; glass pass 0.14 ms before and
  after, off frames byte-identical). Tried and dropped: a dashboard reflection in the windscreen (user's call).
- Specks (ours, 2026-11-01; `splat` in `glass.wgsl`, `mud_color`, `hidden` in `glass/mod.rs`): mud specks take the
  stage's dust colour against the neutral dust, as the car's dirt does (snow specks keep theirs); radius 1 to 5 mm
  (was 2 to 7), twice as many a unit of spray, the auto wipers at 1500 (`MUD_WIPE`; 600 until 2026-11-21, user: they
  came on too soon; the glass keeps at most 2500 a m², 2250 on the quattro's 0.90 m²); each a ragged blot thinning to
  its edge with up to 4 fine droplets thrown up the glass around it. Seen from inside, a speck behind a sun strip or
  printed band is hidden (what the glass lets through there, from 0.1 to 0.4; the printed bands of the Yaris, Fiesta
  and i20 hide them on damp Sipirkakim). By the stage's wetness (`glass::Mud`): the tint goes from the drying mud to
  the car's wet dirt colour, the size from 0.7 of the radius dry to 1.2 wet, and seen from inside wet mud lets 0.4 of
  the light through (`MUD_WET_THROUGH`). Dry tarmac and snow shots byte-identical.
- Water redone (ours, 2026-10-31; `lens`, `film_cell`, `ribbon` in `glass.wgsl`; `flow`, `merge` in `model.rs`): a drop, bead or
  ribbon is clear water, not a white cap: it lays 0.85 (0.55 for a ribbon's weight) of a lens over what is drawn behind it
  (replacing the pixel left drops darker than the hazy glass), the frame seen mirrored through its centre 5x its offset,
  a thin dark outline and a small highlight (the lens's up as of the wipers below). Pixel offsets
  come from the quad's screen axes (`Out::pixels`). Beads: two layers (laid out as of the 2026-11-02 bullet below), shown for
  `1 - exp(-2.5 film)`; under two pixels a bead has no outline. Film: the frame through a wavy sheet (noise slope, 2 px), 4 taps
  streaked along the airflow, patchy; no flat veil. Sim (as of the bullet on drops at rest below): drops that touch merge
  (volume kept, every 1/60 s, swept by x); drops from 2.2 mm lay a ribbon (kind 7, 2.5 s) every four radii from their own
  volume and a bead beside it (5 s), so they shrink and stop; a blade leaves 0.1 of the film and clears water within
  `BLADE_PAD` (8 mm) of the angles it swept. Wiper schedule and drizzle mapping unchanged.
  Cost at 1080p heavy rain (GC8 Luceram, `--profile --frames 120`): "particles, rain" 1.12 to 1.18 ms, drawn-only frame 7.88 to
  7.98 ms. Dry and snow cockpits and chases byte-identical. Open: heavy rain at a stop reads less speckled than before (fewer
  tiny white specks, by design); the 131 Abarth shows no windscreen water at night (its glass is not charted, as before);
  `--sequence` with `--live` now ends on `--at` (the car moves between frames; before it started there and stood still).
- The wipers on the water (ours, 2026-10-31; `last_wipe`, `bead_share`, `smear`, `ridge` in `glass.wgsl`,
  `model::Stroke`): the glass keeps the blades' last 4 strokes and each pixel finds when a blade last passed it. Behind
  a blade the film and its beads build again from nothing at the rain's rate, in a new layout each stroke; a smear of
  fine arcs dries in 0.5 s; the gathered water rides along the leading edge as a lumpy ridge, left lying where a stroke
  turns (0.1 s, then the drops the blade leaves). The glass steps by the step clock's time between frames, as the blades do (a payload period a frame
  ran it at half the blades' pace in a 6.9 ms sequence). The blades turn about the normal of the plane that best fits
  the glass over their sweep (`Windscreen::turning_axis`): about the chart's normal the GC8's blades sank 7 cm into it
  or rose 10 cm off it at the top of the sweep, 70 px off the line they wiped as seen from the seat; now within 2 cm.
  Lens: the sky's light (0.7 of `Frame::light`, at most 0.45) below an upturned line, a crescent in the lower rim, the
  outline darker on top, its up the screen's (a running drop's lens was upside down). The drops feel gravity less the
  car's acceleration (`felt_acceleration`: the velocity's change, smoothed over 0.25 s, at most 30 m/s²): braking runs
  them down the glass, a bend sideways (GC8 Luceram: 4 to 5 m/s² braking, 2 to 4 cornering). Dry M3 621 cockpit within
  0.2 of 255 on the glass. `--sequence` with `--live` showed the last frame each time (`Playback::step` is relative).
  Open: with `windscreen` the cabin's reflection, now over the water, lifted the dark view about 30 of 255, the
  heavy-rain look's main haze (now drawn at half, below); the blade meshes' frames stand 1 to 5 cm off the glass.
- Where a wiper turns and wipes (2026-12-25, `wiper_of`, `model::Wiper`): about its node's place when that is within
  12 cm of one of its ends (all 438 interior wipers of the retail and RSF cars), else (our cars' nodes stand at the
  car's origin) about the end two of three signs tell (`spindle`: lower on the glass, thicker, off the rubber's line;
  right on 416 of the 438). The lower end alone, the rule before, took the tip on 46 (both of the Civic FN2's, the left
  one of the DS3s, C3 and C4 WRC, 207, Fabias and others). The water is wiped along the rubber's edge, at the angle
  `park + offset / r + bend r` of the chart: along a line out of the pivot the ridge lay beside the blade (Golf, Saxo,
  Sierra). Faces under 0.1 mm2 are left out (the Sierra's specks).
- Drops at rest and on the move (ours, 2026-11-01, user: "the drops move around too fast/aggressively"; `flow`, `leave`
  in `model.rs`): drops land 0.7 to 3.5 mm (cubed; 1400/m2/s still, 50 more per m/s), bigger ones only by merging. The
  pin goes as `16 (2 mm / r)^2` m/s² (the edge holds by its width, the pull moves the mass; was `8 (2 mm / r)`): on the
  GC8's glass (gravity 4.1 m/s² along it) drops run from about 4 mm, on a side window from 2.5 mm (no side factor now),
  small ones hold through the car's 3 to 6 m/s² of felt acceleration (p50, p90 on Luceram, as large as gravity along the
  glass). Grip 0.7 to 1.5 a drop, times 1 +- 0.6 over 4 mm noise patches; a running drop holds at 0.85 of its pin, so
  it stops on grippy patches until it grows. It follows its pull over 0.15 s (holds under 4 mm/s) at
  `0.006 (r / 2 mm)^2` m/s per m/s² beyond the pin, at most 0.2 m/s. The airflow's sideways share grows from the
  middle out. Where a blade turns or parks it leaves 0.05 of the water it swept, up to 24 drops of 0.6 to 2.5 mm (cubed),
  1 to 14 mm ahead of it (squared). Luceram heavy rain, 8 s in at three points: drops sliding 29-38 % to 6-10 %, their median speed 12-16 to
  2-3 cm/s (90th 60 cap to 7-12); over the 75 s drive 0-9 % slide. Frame cost within noise (drawn-only 20.4 to
  20.6 ms, glass pass 3.75 to 3.78 ms, 2000 to 2500 drops on the glass against 600 to 800). User: "looks pretty
  realistic now".
- Softer and less alike (ours, 2026-11-01, user: "the culmination effect from the wipers is a bit too harsh", "more
  natural and random", "real drops aren't that perfectly round", "the interior a bit less reflective"): the blade's
  ridge 2 to 7 mm wide (was 3 to 12), 0.6 of a lens, sheen 0.08 of the sky (0.35), left lying 0.1 s (0.25): where the
  blades turned it read as blocks of white foam. Each lens its own (`vary`): 0.3 to all of the sky share and of the
  crescent (now 0.2 from 0.3), its outline 0.75 to 1 as dark, its highlight shifted. Outlines (`outline`): ragged 0.12
  to 0.28 (was 0.04 to 0.2; beads 0.15, were round), up to 0.35 longer one way, each its own way. Beads patchy over
  4 cm (0.25 to 1.5 of their share); rain and snow in gusts, +-0.5 over about 2 s (`GUSTS`). The cabin's reflection
  in the windscreen at 0.5 (`CABIN_REFLECTED`; 0.3 since 2026-11-27, user: too strong in the Fiat 131). The pale shapes high in the GC8's windscreen at Luceram's hairpin are
  the stage (they stay with the pane and the film off). Cost within noise (GC8 Luceram heavy rain, drawn-only 20.38 to
  20.41 ms).
- Beads at random and drops on the move (ours, 2026-11-02, user: drops "on a grid", "many are just static, sticky";
  `bead_layer` in `glass.wgsl`; `flow`, `skid` in `model.rs`). Beads were one to a square of 5x5 and 2x2 a film cell,
  kept inside it (the big ones at its middle), nearly every square filled: a jittered grid, fixed until wiped. Now two
  lattices in the pane's metres (5.5 and 12 mm, turned 0.53 and -0.97 rad off the chart), a bead anywhere in its
  square with radius 0.8-2.5 and 1.5-5 mm (cubed), looked up among the 2x2 nearest squares; each lasts 3 to 9 s of
  standing heavy rain on the pane's landing clock (`Glass::landed`, faster at speed), then another lands in its square.
  A bead shows only where the pixel's last wipe is its square middle's (cut at a stroke's edge). Model: `AIR` 0.05
  (0.025 about evened gravity at rally speeds), a landing drop skids along the airflow at 0.002 of the car's speed,
  `MOBILITY` 0.004 (0.006), grip patches turned 0.6 rad, and past `MOST` the still drops go first (at speed the cap
  took drops under a second after landing, running or not). Sim (1.06 m2, 4.1 m/s2 along it, heavy rain, wipers off,
  8 to 12 s): sliding at 15, 25, 35 m/s 0, 0, 7 % to 27, 61, 100 % (skids included), median 1.5 cm/s at 25 and 4.3 at
  35 (p90 9); standing unchanged. Glass pass (in "screen reflections", GC8 Luceram heavy rain cockpit, 1080p) 3.90 to
  4.28 ms; the 36 shots: rain ones change, the rest byte-identical or within 1 of 255 on a few pane pixels.
- Glass CPU (ours, 2026-11-02, user: "the cpu latency it added"; `Drawn::draw`, `Glass::merge`, `pane_drops`). samply
  of `Drawn::draw`, GC8 Luceram heavy rain cockpit, live frames of 5 periods: one drive frame a frame drawn 2.2 to
  1.0-1.15 ms, twelve 6.0 to 2.75 ms. `MOST` and `TRAIL_MOST` are per square metre now (a side window held 3-4x the
  windscreen's density; four of them about 1800 drops each, was up to 6000); the panes' cells seen from inside made
  once, model space; the film's corners once each (were four times a cell); one instance buffer kept; the merge
  sweep over an (x, index) copy reaching the largest radius, not 2 cm (3x faster); the drive's frames stepped
  together up to 1/60 s, ending where the wipers turn and at the frame shown (a seek's 8 s warm-up in ~480 steps, was
  1142). Drop counts and the blades unchanged. Left: the upload (18k instances of 112 bytes, ~0.2 ms) and a step
  (~0.5 ms: merge, flow, wipe).
- Beads (ours, 2026-10-26): the film's cells draw the small drops too many to be drops of their own. The film builds to the rain's amount, less with the airflow, and the wipers clear
  the beads with it (drops alone covered 1.3-2.1% after 12 s; more drops cost ~5 ms a step at 100 km/h). Shows with
  additions off too (user-approved); cockpit heavy 13.1 ms before and after.
- Drizzle (2026-12-21) keeps intensity 0.5 for intermittent wipers. `Precipitation::shower()` gives streaks and
  glass drops and film a rate of 0.0625, down from 0.25. Heavier rain and snow keep their rates.
- Side windows (ours): each side window its own glass (drops, trails, film, mud; no wipers, no bugs), drawn on its
  exterior pane; 0.3 of the windscreen's rain and 0.1 of its spray, landing low.
- The window draws the particles before the glass (2026-11-25, `draw::car_lens` works out the camera first), as the
  screenshots and the video export do: the glass took the last frame's spray.
- The pane itself from inside (ours, 2026-10-30, with `windscreen`; kind 6, `pane` in `glass.wgsl`): a cell per film
  cell, drawn over the water (its inner face is nearer the eye; under it, drops hid the cabin's reflection): Schlick
  loss through both faces, a patchy dust film scattering the sun (forward and broad
  lobes, the stage's shade from sun cascade 0) and the sky, thinner in the wipers' sweep, specks, dried water spots, and
  arc scratches that glint where `dot(t, sun - view) = 0`; side windows half the dust. Dropped: dust in arcs along the
  blade (noise stretched along the arc read as even concentric rings). The cabin reflected in it (2026-10-30 to
  2026-12-03, removed by the user's call): a mirror pass of the windscreen's mean plane (the mirrors' fifth image layer,
  every 2nd frame) weighed by `F (1 + (1 - F)^2)` at 0.3. 1.2-1.3 ms a frame at 1080p (golden 532 Clio; the stage in it
  0.1, the cabin the rest) for a reflection that barely showed: off, it and a proof of concept that reflects each pixel
  about the curved glass's normal (a cubic fit of the height grid) and marches the pass's depth
  (`render/windscreen-reflection-bake`) read alike in the 621 i20, Luceram Fiesta, golden 532 and night Sardian Clio
  cockpits (the dash is dark, the reflection at most a few levels), and the flat pass mirrored the printed sun strip
  into itself (a milky lift on the band). The frames now match the pass's reflection term at 0, byte for byte. Tried
  and dropped before: a screen-space march over the frame's depth (the dash under the glass, what the glass mostly
  reflects, is hidden from the eye behind the dash's crest). Normal: the chart's mean plane (the grid's stepped heights striped per cell). A cell is its four corners
  exactly (the low one and the others' offsets, `Drop::far`), each from its integer film corner: drawn as a centre and
  two axes the non-planar cells cracked into dark lines along every third cell edge (where the 48 x 24 film corners
  meet the 64 x 32 height grid's edges) and pinholes; a hair of overlap instead showed a bright grid (Clio Rally3
  Wythop, 2026-10-30). The film corners lie on the glass's triangles (off the glass at the nearest point's height;
  the grid's stepped heights cut the film in stairs where it meets the door trim, and the nearest triangle's plane
  threw cells off the glass), and each cell is cut at the glass's outline over a pixel by its corners' signed distance
  to it (`Windscreen::edge`, `Drop::edge` over `PANE_EDGE` 5 cm): kept or dropped by corner, the film ran up to half a
  2 cm cell past the glass in 50 px stairs (Clio Rally3 A-pillar fringe; the Escort's pillar edge). The outside's
  light on the pane (its dust, specks, spots and scratches) is weighed by what the
  window part's texture lets through, `1 - alpha` of its blended faces (`glass::Tints`, read at load from the
  interior set's window parts, `MeshDamage::window`), at 4 steps across each cell (`gpu::PANE_TINTS`, 5 x 5 samples
  of 4 bits a cell; at the corners alone the sky's light lay on the strip's lower 2 cm, a pale band over the black,
  Clio Rally3 (42, 43, 35) against the strip's (9, 17, 8), now the strip's): the Clio Rally3's printed sun strip glowed brown
  (0.37 against 0.05 with `windscreen` off) and now only shows the cabin reflected in it. Dust 0.4% (was 1%: the view
  went milky toward a low sun; dark trees +0.15 in display value, now +0.08). Against onboard footage and matched
  frames (2026-10-30; M3 E30 621 13:00 heavy cloud, Fiesta Rally2 Luceram 08:30): the glass hazes toward a low sun and
  reads clear away from it, with a few faint streaks and no visible dots or rings. Dust 0.6% with the broad lobe a
  tenth (was 0.4% and 0.3); scratches a third as strong, half as many, each a run of its arc (`SCRATCH_RUN`, about
  0.3 of it: whole rings read as a regular pattern of arcs); specks a quarter as many and at most 0.4 mm (orange flecks
  on the side windows); dried spots only as the glass has been wet (`Renderer::wetness` or the precipitation, so none on
  a dry stage), 0.8 to 2.5 mm with a soft wavering rim (drawn rings). The dust's sky light a third (`DUST_SKY`
  0.001, was 0.0032: an even milky veil away from the sun, the golden Clio's view's deviation 34 against 46 without
  it, now 40), and the cabin reflected in the outer face weighed by the texture twice (the strip keeps only the inner
  face's: the Clio Rally3's switch panel over its strip 56 to 35 of 255). Left: the display reflected at the strip's
  edge (lit texels at the Fresnel of 60 degrees, physical; a viewing cone on the backlight changed nothing, its
  display is not backlit at 18:30).
- The pane's veil bounded (ours, 2026-11-28, user: the windscreen went "too opaque, too white"; `veil`, `VEIL_MOST`,
  `VEIL_REACH` in `glass.wgsl`): the dust's sun scatter goes as the sun on the pane, not the view, so facing a low sun
  past shaded trees it hid the road (BMW M3 E36, Chevron 7.7 h, sun 25 degrees: the haze region's mean 66 to 94 of
  255, the dust's sun term 20 of it, scratches and the cabin's reflection about 1). The pane's own light (dust,
  specks, spots, scratches; not the cabin's reflection) now eases toward 0.4 of the view behind it through the glass,
  taken over 5 taps 4 % of the screen's height apart: `most (1 - exp(-l / most))`. A cap on the sky's light instead
  did nothing at 0.008 (the shaded view is far darker than the sky's light). Cockpit shots RMSE 0.5 % at most (golden
  532 Clio: its milky film over the forest gone), the scratch arcs faint.
  View behind blurred (2026-12-13, user: "the same environment but white a bit from it"): the 5 sharp taps drew whitish
  copies of the scenery 4 % of the screen up-left and around where the veil held (911 SC RS cockpit, Embrun-Prunieres,
  4K, facing the sun with dust: the difference from no `windscreen` best matched the frame shifted -96,-96 px; gone
  with `windscreen` off, kept with TAA off). Now the geometric mean of the luminance of 3 x 3 taps a texel apart on the
  screen-space reflections' halvings at about a third of the reach (level 5 at 4K; without them the frame itself): a
  plain mean of one or four taps let a sunlit rock lift the veil over the shade beside it in 32 px blocks. That frame's
  mean difference from no `windscreen` 8.3 to 3.7 of 255 over the screen's middle. Not rechecked on the Chevron view.
- Dials in the reflection at night (2026-10-30, `backlit` in `shader.wgsl`; made for the windscreen's reflection,
  removed 2026-12-03, kept for the mirrors' passes): the windscreen sees the dash some 75
  degrees off its faces, and the flat dials of the meshes showed whole and at their full backlight (Audi quattro A2,
  Helette 22:30: the gauge cluster mirrored over the road). In a mirror's pass a backlit texel shows what a recessed
  face does past its bezel, `1 - DIAL_RECESS tan` of the angle off its face (0.25: 7 % at 75 degrees); the main view
  is unchanged (the A2's dash byte-identical; a recess there hollowed the orange dome lamp that stands out of the
  dash). The dials are about 32 cd/m2 (`DIAL_LUMINANCE`), their 8 % reflection as bright as the lit
  road, and local exposure takes the dials themselves down: the pair read alike. Left: the dome's reflection (a lit
  lamp), the Clio Rally3's display at the top of the glass (seen 45 degrees off from above, physical). The bulkhead (a
  dark strip under the windscreen's foot drawn only in the reflection, hiding the gaps between the dash and the glass)
  went with it.
  Cars without `i_window_f` (the M3 E30) have no glass at all.
- The panes' cells are placed corner by corner (2026-11-13, `glass::drawn::placed_cell`): each corner is a stage point
  of its own and the others' offsets from the low one are taken there. Placed by offsets turned on their own, a
  neighbour's corner landed up to a float's step beside this one's (0.25 mm some km from the stage's origin), the cells
  crossing or parting by part of a pixel: lines of dots along the cells' edges, plain over a bright view (the door
  mirror through the side window; M3 E36 on stage 44, with and without `--mirrors`, single pixels without TAA).

## Tyre marks

Our tyre marks (`tyre_marks.rs`, drawn by `skidmarks_pass.rs`), always: the 1.02 skid marks (emission, rings, fade;
our skid table and texture) were removed 2026-12-03 (user decision), and `--enhance marks` is accepted and ignored.
Measured (ours): the payload edges are 0.20 m apart; the payload's velocity +0x50 is not the patch's; rubber is 0-1 in
the game's payloads, a slip speed in m/s in playback's from poses. `Snowwall_Bottom` (0x58) is the
road's edge: 0.6-9 % of the wheel tracks on the six retail snow stages' drive lines, 25-39 % at 2 m off them.

Width 0.21 m loose/snow, 0.235 m tarmac, swept across the travel. Gravel/dirt:
rut with tread print, light berms; tarmac only when sliding; snow groove; grass flattened; wet darker, a sheen at
grazing views. Sections every 1 m, 800 m a wheel, the last 250 m fading; marks fade 90-220 m from the eye. A seek
replays only the 4 s warm-up, so captures show short trails.

## Ghost

`ghost.rs` (documents the mesh, look, pose and placement), `rbr_gameplay::ghost`, `rbr_formats::ghost`. Ours:
`--best-ghost`. RSF ghosts (`.gch`) are not supported (user decision).

## Characters

`characters/` (documents the spawn, triggers, visibility, crew and scripted events): `.lbs` `(2,14)` items in
`(2,15)` random groups, Lua 4.0 scripts, `.sga` clips, CPU skinning. Generators: the exe's LCG and msvcr71 `rand()`,
`--seed`. In-car crew: chase views only in the game, as the High renderer. Ours (2026-11-10, `CarView::crew`): the
cockpit draws the driver's arms (the faces whose vertices each follow a node from the forearm down most: the eye is
in or behind his head, and his helmet, HANS and body filled the view on the GC8, the quattro, the Clio Rally3 and the
GR Yaris) and the co-driver whole, in the cabin's light (the interior set's marks, 0.12 of the sky seen up through the
windscreen, not baked: `--debug-view cabin-light` has the arms at the dash's level; at 0.4 they glowed); the arms off
by default, the co-driver and the car's wheel on, each chosen in `[camera]` (`driver`, `codriver`, `wheel`; the pause
menu's Camera page, the launcher's Display page). A model's own crew in its interior set (`i_drivers`: the RSF
Fiesta Rally2, i20 Rally2, i20 WRC 2020 and 2021) is not drawn (`car::BAKED_CREW`); behind `Cam_internal` the cockpit
eye saw the driver's helmet from the back (the Fiesta without its `_personal.ini`). Tests: `tests/characters_data.rs`,
`scripted_data.rs`, `crew_data.rs`.
Our crew (ours, 2026-12-03, `characters::incar`; replaces the retail figures, no retail branch): two figures built in
(`assets/crew/`, 5.0 MB; `scripts/crew/build.sh`, repeatable to the byte, credits beside them), so every car, with or
without an install, gets them. Models (2026-12-24): Rocketbox bodies and heads (MIT), the suit subdivided once; gloves on
Blender Studio's realistic hand (CC0) and sleeves of simulated cloth, 13 % longer than the arm so they fold
(`scripts/crew/arms.py`); balaclavas, open-face helmets, intercom booms, HANS, six-point harnesses, a ring-bound
pacenote book whose top page is on a bone of its own. 47k and 48k triangles, 27k of them the arms. The fingers are closed
joint by joint until each lies on the nominal rim (or the book), the thumb along it: solved in the build, not drawn by
hand. The seated pose is the skin's rest pose (no clip).
Per car, from its `.sgc` nodes: the figures
sit at `D_driver_use`/`D_codriver_use`; the driver slides up to 12 cm towards `i_steeringwheel` (80 % of the gap ahead
and up, at the pose's grip); his hands hold the car's rim, its plane and radius measured from the `i_steeringwheel` mesh
(`Rim`: the vertices past 80 % of the farthest from the axis; retail rims 0.16 m, RSF 0.12 to 0.19 m; the Corolla's 5 cm
nearer the driver than its node, which had put the hands behind the rim, low from the eye), 8 degrees above the pose's
grip (23 above level), level about the wheel's axis and the car's up (the node's own roll ignored); elbows down, two-bone
IK on each arm, the arms 8 cm or more from the rim's circle at every turn of a 540-degree wheel in the retail cars
(`crew_data.rs`). The cockpit draws the driver's arms from the shoulder (from the elbow until 2026-12-24: the Alpine's
reclined seat showed the cut). Gear and handbrake moves go to `D_hand R_gear`/`R_handbrake` (and their `p` nodes) with
1.02's move ring (`crew::Ring`, our timings `Settings::ours`), the hand opening on the way and closing on the knob; the
hand on the stick's side makes them (the left in a right-hand-drive car: MAZDA_323_BFMR, the one of 108 RSF models here).
Until 2026-12-24 the posed hands lost the figures' mirroring and were drawn inside out (`placed`).
What they do of themselves (`characters::alive`, 2026-12-24; plain states of the drive's frames, nothing random, so a
replay repeats them): the trunk and the head sway as damped springs on the car's acceleration, in place of 1.02's
`CSigIncarShake` lean (1 to 5 cm under NGP, always zero in the physical car, whose crew sat still); the driver looks
where the car goes and its path bends, eyes first, so into the corner in a slide too; both blink, also while the drive's
clock stands in the countdown; the hands go with the rim to 50 degrees each way (at 100 the top arm hid the dials), let
it slide by 0.25 rad and take a new hold, one at a time, the lower first, not with a hand at the stick or the wheel past
8 rad/s; the co-driver reads, looks up for about 1.3 s every 5 to 9 s, says the calls the pacenotes fire
(`Live::take_calls`, no voice needed; about as long as a call takes, not lip sync) and turns the page after six.
Team colours (`LIVERIES`, `paint`): the suits', gloves' and helmets' navy and orange are repainted at load in one of
eight pairs picked by the car's name (the first as built). Hips
18.5 cm above the seat node: the helmet at 1.02's head height (0.86 m). A seat node turned back (ours, 2026-12-23,
`recline`; `docs/cars.md`) leans its figure about the hips, for cars too low for the upright pose (0.93 m from the hips
to the helmet's top; the Alpine A110's cabin has 0.83 m); no installed car's 496 seat nodes turn by more than 0.6
degrees, so under 2 is upright and nothing else moved. The arms stay bent in every car (shoulder to
grip 0.44 to 0.53 m, fiesta_r2 the farthest, reach 0.557 m). Cost: skinned on the GPU ("The car's moving parts and the
crew on the GPU"), posed only when something moved; eight cars' crews
load one after another in 4.0 s (2.8 s before the new arms). Not culled: from the cockpit eye the co-driver draws no
pixel, but his box stays in the view frustum (behind the dash and door). 1.02's crew (its `.sgc`/`.sga` figures,
`LM_Driver.ini`, the stage characters' crew textures) is no longer read.
Our crowd (ours, 2026-12-03; by hand since 2026-12-04, user decision; replaces the retail people, no retail branch):
our figures stand where the stage's author put people, the `.lbs` `(2,14)` items whose model is a person
(`load::person`: `spectator`, `media`, `marshal` in the file name, or `male*`: the countdown marshal, the finish
walkers, the time card writer), after their `(2,15)` group and load script pick them as the game does
(`Report::people`): `marshal`/`male*` a marshal, `media` a photographer, `spectator` a spectator. No retail person
model, clip or texture is read and their run and trigger scripts do not run. Each stands at its item's point snapped
to the collision ground within 1.5 m (1.02 items off by up to 0.46 m), turned as the item about y; the `*_flip.sgs`
models face the other way (within 12 m of the driveline 241 of 242 face away at the item's turn, 1254 of 1279 others
toward it), so they get 180 degrees. Two items on one point (the finish walkers) stand 0.8 m apart. The figure and
its clip phase are drawn from the item's id. An item whose load script is missing but whose script name is a person's
(125-Sardian's `MAPS/GENERIC OBJECTS/SCRIPTS/load_spectator_standard_NN.lua`, not installed here; its items stand
unturned) is a figure too, facing the nearest driveline point. A stage with no hand-placed people (BTB, AC, DR, the
rally school, 1.02's track-4 and 68-89) has no crowd; a stage can list its people in `people.ini` (`notes/btb.md`; those converted
from Assetto Corsa Rally do), and they are our figures too. The 1.02 stages place only marshals and photographers (seed 0:
0-49 a stage; no spectator item is picked). Counts, before (automatic) and after: track-54_E 9 and 14, track-55_O 31
and 49, track-34_E 22 and 39, 109-Sipirkakim II 66 and 36, 125-Sardian 108 and 99, Akina 80 and 0, Bareyo 142 and 0.
The animals, birds and props stay retail; the people modelled in a stage's own meshes stay. The 1.02 flip scripts (`load_car_flip1..5`) are not run in
the viewer: a call for help shows our own scene ("Recovery" below); `rbr-standalone`'s flip handles are untouched
(physics).
Recovery (ours, `crate::recovery`; replaces the car-flip spectators and the mode-13 camera): on the outside
assistance's call the picture fades out, the physics places the car in the dark (0.5 s), people put it back on its
wheels (code 1) or push it on (codes 2, 3), seen by a bystander's hand-held camera, and the picture is back in the
player's view at 3.95 s, before the controls are (4 s). Presentation only: the physics' car stands at its place
throughout; `Playback::stage_car` draws the car where the scene has it (`Staged`: pose, wheel travel, wheel roll) and
the particles leave the physics car's wheels out meanwhile.
- All of it is planned once, when the car is placed (`Characters::plan_recovery`, 10-80 ms, in the dark), and read by
  the time since the call, so a replay or a seek shows the same scene. No place for it (no ground for four wheels,
  nobody can hold the car): no scene, the player's view comes back at 1.35 s.
- The car (`recovery::car`): its shape is its own drawn outside, dented as it is. Righted, it lies where its outline is
  lowest, is rocked, heaved to its balance (where its centre of gravity is highest), falls about the tyres' edge under
  gravity and settles on springs, 2.2-2.5 s after the call; pushed, it rolls 2-3 m along the road to its place.
- The people (`recovery::crew`, `body`): five figures (`crowd::CREW`, each stage its own), four at the car, a marshal
  who warns the road behind. Hands on points of the car's surface, steps planned under the hips, two-bone IK over each
  figure's idle. No two do it alike: a `Manner` each (low and hard, a shoulder first, one who runs up for the last
  heave, one careful), with lags, sways and holds of their own, dealt and varied by the call's time. They keep out of
  the falling car's section where they stand (`Motion::stands_out`; letting go sooner where they cannot reach over it).
- They run off (`recovery::about`): once the car stands (0-0.45 s after, each in its own time) they turn and run at
  2.4-3.9 m/s, the walk and run clips by the ground covered, to a free place each: 4.6 m off the driveline and the car's lane
  or, along a fence or a bank, back behind the car; by a way clear of solid things, cut-out ones (0.75 and 1.15 m up),
  bystanders and each other, never across the car's nose or in the player's view behind it. They are off the car's way
  by the time the controls are back, turn round and cheer until 14 s, or until the car is 70 m away or where they stand.
- The camera (`recovery::camera`): ten places round the car at three distances, scored by what each sees of the people
  and the car past the stage's faces (cut-out ones too), other people and the car itself; the lens fits them. The car
  lies on the side it lay on unless the scene is seen far better on the other (a bank, bushes).
- Sound: the landing plays the springs' hardest thud and a body impact, the crew adds its spectators' bed while it cheers.
- No scene on ground steeper than 20 degrees (the physics places the car on the road).
- `viewer --recovery-at STEP,left|right|stuck` plays it anywhere in a drive. Checked on eight 1.02 stages and eight
  RSF and DiRT Rally ones (gravel, tarmac, snow, night), and the recorded calls `drive-rcv-help-corolla-34` (1957)
  and `drive-rcv-stuck-206-64` (2700).
Figures (`characters::figures`, `assets/crowd/`, MIT, `CREDITS.md`): 27 Microsoft Rocketbox avatars (18 spectators,
6 marshals, 3 photographers) built by `scripts/crowd/build.sh` (Blender 5.2, `rb.py`, `pack.py`; specs in
`specs.json`) and embedded with `include_bytes!` (12.7 MB): colour maps only (body 768 JPEG, head 256, hair mask
256 PNG), toned `-modulate 92,80` to sit with the stages' materials, weights as bytes, UVs as shorts. Clips are stored
once per sex (`clips_m.glb`, `clips_f.glb`): one 3ds Max Biped, so a bone's local turn plays on any figure by its name,
the hips' travel scaled by the figure's hip height; 15 samples a second (walk and run 30), still channels as one key,
the face's bones left out. Ours on top: a vest from the body's trunk laid on its convex hull 7 mm out (open jackets
and the bust bridged, V neck, straight hem), a DSLR with a white telephoto lens on the photographer's right hand, and a decimated far mesh
per part (`*_lod`, 0.2-0.35 of the triangles). Snow stages (`stage.snow_ground` or the stage's folder) cast only the
20 figures dressed for it (`specs.json` `snow`: jackets, hoodies, long sleeves; no short sleeves, shorts or bare
arms), no hats: fitted beanies (2026-12-03) read as bowls or helmets over the hair and were dropped.
The construction workers' helmets are removed (marshals). An open cardigan under a vest read as a bib:
the photographer woman is Female_Adult_08 (a tee).
Cost (`RERBR_CROWD_DUMP=1` prints `apply` split into choose, pose, skin, upload; 1920x1080, ultra): near figures
(< `LOD_NEAR` 30 m) draw their full meshes and re-skin every frame, the far ones their LOD, re-skinned one frame in
`FAR_EVERY` 4 past `NEAR_SKIN` 50 m, none past 250 m; skinning runs on rayon. Akina's hairpin under the automatic placement, 20 figures in view
(55k vertices): pose 0.1-0.2 ms, skin 0.6-0.8 ms, upload 0.1-2.4 ms (the staging belt's first touch of a chunk);
GPU against main (no crowd there) at the same view: scene pass 2.19 vs 1.98 ms, sun cascades 1.61 vs 1.38 ms, the
frame within its noise; Bareyo's start (3 near): apply 0.5 ms. Not GPU-skinned: the motion pass takes the CPU
vertices (`motion::given`). Captures: `/tmp/night/crowd-final/README.md`; by hand, before | after:
`/tmp/crowd-hand/pair-*.jpg` (not kept).

## Rescue helicopter (ours, 2026-12-03)

`rescue/` replaces the retail scripts' helicopter (`load_/run_rescuechopper.lua`, `rescuechopper.*`; no retail branch)
on every stage, install or not. Model: `assets/helicopter/rescue_ec135.glb` (EC135 by Proxecto cREAgal, CC BY-NC-SA
4.0, `CREDITS.md`; 4.8 MB, 50k triangles, made by `scripts/helicopter-convert.py` in Blender), built in; nodes `body`,
`main_rotor`, `tail_rotor`, metres, +Y up, nose +Z; JPEGs to DXT1 at load (~130 ms). Trigger: the flow's retire codes
1 and 2 (`take_rescue_call`), key K, `--rescue-at STEP` (first frame at or past it). `site::plan` (3–40 ms, seeded by
`--seed` and the step): rings 20–90 m round the car, a local probe from collision plus drawn solid faces (the retail
`.col` covers only the road's edge), slope, skids, a 6 m disc, posts, people within 7 m, foliage cover (alpha-tested
faces, 1 m cells sampled over each face: forest cards are long), 10 m off the driveline; tiers Clear, Road (on the
road), Fallback (35 m ahead). The way in: the eye on the road nearest the car that sees the site, the approach turned
until 420 m of clear path. `flight` (pure): 35 m/s cruise, flare and descent, touchdown at 19.5 s (retail 19.6), rotors
wind down from 24.5 s; it stays. Helicam (mode 8) while under `HELICOPTER_TIME`; the retail Burst/Smoke dust fed with
its position. Cost: 0.9 ms CPU a frame while it moves (44k vertices transformed, 3.9 MB uploaded, like the car's
parts), none once the rotors stop; helicam frame 1.6 ms GPU (62.8k triangles) on 64_E. Test
`scripted_data.rs::the_rescue_helicopter_lands_on_clear_ground_near_the_car` (64_E: Clear, 90 m). The viewer drives it
and the characters as one `actors::Actors` (load, step, camera, apply, sound, dust) on the scene's one collision probe;
its dust types are `rescue/dust.rs`.

## Fences and dials

Object-lane wire (#45, `decals::blend_objects`). School 81's `FENCEBIG_TILE` passes 25% at 128×128 and none at
16×16, then has uniform alpha 51 at 8×8. A single cut would keep either the whole tile or none. Upright structures
lost to the 60/255 cut at ⅛ size blend their filtered alpha scaled to the finer level's coverage. That footprint and
the transition over the first two mips are guesses. The near view and the sun still cut individual strands. The
golden-hour probe runs before the move, and other draws keep the original texture. The `.fnc` lines below are separate.

- Car textures' own night glow (ours): `X_glow.dds` beside a car texture `X.dds` is its emissive mask (`StageTexture.glow`, read in `car/files.rs`), lit by `backlit` like an RBRHUD gauge's `emissive_mask` (`views.glows`, alpha unless DXT1, no day term); an `Image::Dial` texture keeps its own mask. Checked on DiRT_131 `dr_int_main` at 22:30 (interior lit) and 14:00 (byte-identical to without). A lit lamp's part (`lit_class` 3) with a glow mask shines by the mask's colour in `lamp_shown` instead (where and in what hue it shines) and takes no backlight; retail cars have no such masks, so they are unchanged.

`fences/` (documents the cloth, spans, posts and textures): `.fnc` lines as `CFenceHandler` cloth, pushed by the
car's `c_e_body`. With the own light (ours) the lines carry their normals; fence meshes skip `on_foliage` and
`with_plants` (the 45_O net was a "plant", glowing in patches). Without the own light they stay facing up;
additions off equal on 64_O, 45_O, 61_M but 1 to 2 pixels by 1 (shader codegen). Cost: +0.17 ms scene at 1440p with
a net filling the view. A torn line's rewrite has occlusion 0 (no bake), as before. Procedural fence textures (ours, 2026-12-02): `textures()` builds them in code (`stand_in`), RGBA8 with mips; `Textures/fence.dat` is not read (`viewer --retail-fences` and `examples/fence_review`, the A/B against retail, removed 2026-12-03, user decision; `examples/fence_where` lists a stage's groups). Per kind, laid out as the retail tiles measured (flat colour, top and bottom texel row at alpha 153): tape 32x16 with vertical bands (Mb red/white 12..21, Au/Ho/Us 8..24) or diagonals (Ar, Br, Rs, `fence_tile02`), plain 16x16 `fence_tile03/04/06`; posts 16x64 with a per-country band, plank-column grain and rust streaks; 8x8 `fence_pole_*`; nets `fence_tile01/05` 32x16 frame with chamfered corners and clear middle (alpha 255, 119 fringe, 0); barbed wire 32x8 one strand with barbs; seeded noise, no dependency. `signs_road` (512x512 atlas, 25 stages): fence lines use only its four pole strips (TYPES rows 5, 7, 9, 11, u .816..992, v .03..73; `.fnc` post types 4/6/10 as the rail texture; no UV reaches the sign faces), so ours draws those strips at the retail layout (black, blue, red, grey, shaded round) and leaves the rest clear (scan of 859 `.fnc`: 421+24 groups post 4, 32+15 post 6, 75 post 10). `Untitled` (Biskupice 424/425) is in the texture list but no group uses it. Cost: 4 textures with the atlas 2.4 ms, against 0.6 ms to read and unpack fence.dat. Install renders of ours differ from retail in tape/post pixels only.
`dials/` (ours): a community car's
needles and displays from RBRHUD's gauges, drawn into the dial textures from the HUD records.
`needles.rs` (ours): a model's needle meshes turned about their pivots by its gauges file
(`notes/cameras-hud-launcher.md`).

## Static wet roads (2026-12-20; the water map 2026-12-21)

Since 2026-12-21 the stage's water map (`notes/water.md`, the map the physics reads) places the puddles, sets wet
tarmac's film thickness and the damp road's patches, and the spray's and the sound's standing water (user decision:
it replaces the tuned placement; `renderer::water_map`, `map_water` in `water.wgsl`). Gone: the noise puddles, the
gravel's wheel-track water and the vertex lowness. Off the map (ground the collision does not call road) the film keeps
its noise and no water stands. Drizzle on damp tarmac (2026-12-21) breaks up the sheen by the film's patches and the
map's wetter spots, roughness 0.40 down to 0.13.

## Enhancements

`renderer::Enhance`, `--enhance a,b` or `all`. Our lighting is the only look (user decision 2026-12-03: the retail
look, the renderer with `lighting` off, removed with its passes, shader branches, sky and cloud faces, fog, car
light and baked light maps; `viewer` with no `--enhance` draws our look; `lighting`, `cabin`, `anisotropy`,
`decals` and `water` are always on, and `--enhance` accepts and ignores their names). Checked: 6 scenes (580 day,
Luceram rain cockpit, Gabiria night, 621 fog, Komarov snow, Pirttikulma mirrors cockpit) at each preset, 24 of 24
pixel-identical before and after (two baseline runs: one pixel of noise on Gabiria night). The screen-space
reflections' fallback without the surroundings cube now reads the sky and the probes, as the stage does (it ran the
retail sky: those pipelines never set `LIGHTING`); unseen at the presets. Left: `blur`, `grass`,
`grass-light`, `relief`, `wet`, `windscreen`. The launcher's Quality section (`graphics_page::Graphics`, user decisions
2026-10-29) sets them by preset (Low, Medium, High, Ultra by default; Low is our lighting at `--detail low`, below "Low
preset") or one by one: 16x anisotropic filtering, the soft decals and the flowing water always on (free or next to it); the soft contact shadow and our tyre marks always drawn, with no switch (the launcher's toggles went 2026-11-19, the old keys are not read; the retail decal and skid marks and the `contact` and `marks` names 2026-12-03, `--enhance contact,marks` accepted and ignored for old replays), `wet` with `--reflections` as "Wet roads" (off; low: no screen-space rays;
medium; high), `grass` as "Grass by the road", Off, Light (`grass-light`) or Dense (`grass`): Light on High, Dense on
Ultra (user decision 2026-11-21; the 2026-10-30 decision against a middle setting, whose half-density field cost more at
4K, predates drawing only the grown cards, and Light now measures cheaper, below), `windscreen` as "Windscreen" on High and
Ultra (user decision 2026-10-30: one switch for the pane and its reflection). Removed: `lens`; `ao`, `msaa`, `taa`,
`wind` (user decision 2026-10-19); `hdr` (2026-10-26: float targets, bloom, exposure and the tone curve are always on); `asphalt`, `gravel`, `snow`, `ground` (2026-11-02, below). Older settings and names are
not read (user decision). The launcher's render scale is 100 % (TAA) by default, else 100 % (no TAA), 87, 75, 67 or
50 %: below 100 the TAA upscales (user, 2026-11-01: at least 50 %; 75 kept, older settings hold it), and at 100 the
TAA either resolves the jittered frame or is off (user, 2026-11-27). 100 % (no TAA, `viewer --anti-aliasing off`) draws
each pixel as it is: the sharpest stills and cheapest frames, but jagged edges, shimmering cut-outs and no motion blur.
A saved `anti_aliasing` below 100 % reads as TAA; an explicit `viewer --anti-aliasing off` stays for the byte-identical
checks. The default frame was
byte-identical before and after (chase, cockpit, heavy rain, 1920x1080).

| Name | What |
| --- | --- |
| ~~`anisotropy`~~ (always on) | 16x anisotropic stage samplers |
| ~~`cabin`~~ (always on) | cockpit lit by its baked sky share, sun only through glass, interior set clear of the stage fog; with the day's light the interior set takes it as the lit draws outside do (45O Xsara and the Evo IX, dry, wet, fog; scene pass within noise; additions off byte-identical, 2026-10-25); the car's glass drawn from both sides, so the far window seen through the near one tints too (the game culls it) |
| ~~`decals`~~ (always on) | Soft ground decals blend after the stage (skid marks on 129, 369 and 370 and sand patches on 129). Upright objects keep the cut except for [fine wire](#fences-and-dials). |
| ~~`lighting`~~ (always on, 2026-12-03) | our lighting in place of the game's look (2026-10-27: one flag for the former `sky`, `sun`, `occlusion` and `clouds`; the half-on looks, the 2D cloud layer and its cloud-face lighting went): the physically based sky with aerial perspective, volumetric fog (height fog, the sun's shafts, the lamps' beams, dust) and volumetric clouds with their shadows; sun shadow cascades and sunlit foliage in place of the baked light maps; ambient occlusion and bounced light computed at load; reflection probes; screen-space ambient occlusion (GTAO, half size, 2026-11-25); the day's exposure. Details below |
| ~~`hdr`~~ (always on) | float targets, glare (bloom until 2026-11-05), histogram exposure, Natural Mod Filter 42.1's tone curve (`post.wgsl` `tone_curve`, since 2026-11-21, below; GT7's from 2026-11-05, AgX before; what follows on GT7 is its history); the exposure's limits follow the clock's light, heavy rain or snow a fifth darker, heavy cloud 15% more saturated. Local exposure: where the bloom blur is over 2 stops above middle grey (2.5 by day since 2026-12-05, and no more than a stop over the pixel's own light, below), 0.6 off (0.8 since 2026-11-16), so the night beam keeps the road's texture (45O cockpit 23:00: 24% clipped, now none); post pass 2.91-2.94 ms; additions off byte-identical (2026-10-25). Tried and dropped: a 97th-percentile cap (blacked out everything around the beam). Daytime exposure under our sun lighting (`Enhance::lighting`, 2026-10-27; `post::SUN_EXPOSURE` 1.5, `DayLight::sun_share`): 41M chase noon lit grass (188 207 141) to (166 184 124), road 190 to 137; 45O noon grass green 165 to 121, road 178 to 115. 1.5 keeps sunlit grass above a photo's 120-140 green; 2 crushes the shadows (31 to 24). AgX contrast followed the adapting light (Stevens effect): day p95/p99 up ~10 levels, p5 down ~6; post pass 3.34 to 3.35 ms; additions off byte-identical. GT7 in place of AgX (user's pick on the lighting sheet, 2026-11-05; Polyphony Digital's SIGGRAPH 2025 operator, MIT, `notes/references`): its curve per channel blended with its intensity in ICtCp, chroma fading only near white; the exposure's middle grey (`KEY`) where GT7 shows it at AgX's sunny display grey (0.415). No contrast by the adapting light and no 1.1 saturation (AgX's). Sheet, 7 views x 6 hours x dry/wet/fog, AgX against GT7: mean luma within 1-3 levels, p95 up 3-16 (day dry 155 to 164, dusk dry 162 to 175), clipped pixels 0 to 0.3-2.8% (the low sun, the night beam), chroma 5-20% lower, nights about a level darker. Post pass 0.27 to 0.34 ms at 1080p, 0.84 to 1.09 ms at 4K (45O chase, RX 9060 XT radv). It reaches white about 3.3 stops over middle grey; the same operator drives HDR displays by its peak alone. HDR output (`viewer --hdr`, the launcher's HDR, off by default; 2026-11-05): `Rgba16Float` in extended-range sRGB where the display reports its headroom (`hdr_output::choose`: Metal's EDR), else HDR10 (BT.2100 PQ, `Rgb10a2Unorm` on DX12) or scRGB (2026-12-12: Windows with Use HDR on; Linux on a Wayland compositor with HDR, or gamescope, where the Vulkan driver offers them; experimental, only with `RERBR_HDR=1`, `hdr_output::offered`), else SDR, logged and on the loading screen. HDR10 and scRGB draw the frame, the HUD and the menus into an `Rgba16Float` texture as on macOS, then `hdr_output.wgsl` writes it into the window: extended sRGB to linear, times the paper white (cd/m2), BT.709 to BT.2020 and PQ, or over 80 for scRGB; the headroom is the peak over the paper white (`hdr_output::Levels`: `--hdr-paper-white`/`--hdr-peak`, else DXGI's SDR white and peak on Windows, else BT.2408's 203 and 1000; Linux's Vulkan reports neither). No HDR metadata (wgpu 30 has no call for it). GPU tests: 1 at 203 cd/m2 to PQ 0.5806, 4 times it to PQ(812), scRGB 1 at 240 to 3. Windows HDR off: DX12 still offers PQ, so `coarse.high_dynamic_range == false` keeps SDR. The paper white stays at the display's SDR white (1) and the curve peaks at the paper white times the display's live headroom (`tone_map_headroom`, read each frame; `HDR` override in `post.wgsl`), so the HUD, egui and the loading screen draw unchanged and screenshots and videos stay SDR. SDR byte-identical on the 11 light-level scenes; offscreen `Rgba16Float` on 44E's lake: headroom 1 within 0.6/255 of SDR, headroom 4 leaves coded values under 0.7 unchanged and takes 5.3% of the pixels (glints, sky) past white up to srgb(4). Seen on a 14" MacBook Pro's XDR display (potential headroom 16): looked good (user, 2026-11-05). Glare in place of the bloom, with the light sources at their real luminances (2026-11-05, after GT7's course; `post.wgsl` `glare_weight`): the Airy pattern of a round aperture over the chain's six levels (least squares, 27% rms in log), the F-number a camera at 1/125 s and ISO 100 takes for the adapting EV100 (f/1.4 to f/22): 5.4% of the light spread in sun, 0.5% at dusk and night; the bloom spread 6% always. The car's lamps (Lights) and, with the sky's tables, the sun's disc at its real size (0.27 degrees, pi times the day's sun over its solid angle) are drawn at their luminance, held under 30000; the local exposure reads the frame's light at most 8 times the display's white (uncapped, it darkened the car's rear about the tail lamps; at white, the night beam burnt out: 45O chase 23:00 3.7% clipped, 2.4% at 8). Tried and dropped: GT7's glare of the light past white alone (did not show, even 16 times as strong), Karis averaging of the first level (no flicker gain, weaker glare). Sheet against GT7 with the bloom: mean change 0.5-1.1 levels, more than 8 levels on 0.5-2.8% of the pixels, most at night (tail lamps, beam); post pass 0.33 to 0.36 ms at 1080p, 1.09 to 1.17 ms at 4K. A near-primary light past white whitens from its own hue before the curve (`whitened` in `post.wgsl`, 2026-11-05): per channel, a red lamp's core went orange (Rec.2020 red's green, 0.07 of it, clips before its blue, 0.02); now its least channel rises to its middle one from the curve's linear part to 4 peaks, so red holds to about 4 times white, pink by 16, white by 32; a hue whose second channel is over 0.4 of its first (amber) keeps the curve's. Night chase tails of the retail Impreza and 206 within 0.0004 RMSE |
| ~~`particles`~~ (always on, 2026-12-02) | GPU rain and snow, rain rings, lit soft particles, chimney smoke, wheel spray. The rain or snow is decided once (`Scene::precipitation` in the viewer; `Rain::of_weather`, `Precipitation::of`): `--precipitation`, else with `particles` ours by the road, else the game's by the preset. Rings only in standing water, gone past 60 m over the view's cosine (2026-10-25). Rain looks (2026-10-26): 196000 faint streaks at full rain in place of 56000 bright needles, plus a fullscreen rain mist (a fifth of the lamps' light at night); no drop falls inside the cabin; zero without rain or `particles`, so additions off stay byte-identical. Streak look (2026-10-28): `--flyby`/`--camera` eyes take zero eye velocity (they took the car's ~25 m/s, slanting streaks ~40 degrees); `SHUTTER` 1/30 to 1/60 s; dry and damp shots byte-identical. About +0.5 to 1 ms on 45O chase wet, the denser drops another +1 ms on heavy; 30 chase frames without flicker. Drizzle (2026-12-21) uses `Precipitation::shower()` for streak count and glass rates (light rain 0.0625, heavy 1). In-car rain (2026-10-31, `IN_CAR_CLEAR`): none within 6 m of the eye, fading in by 10 m (the cabin alone left long bright streaks across the windscreen; clearing 3 m took a sixth of them, 6 m half, GC8 Luceram heavy); the far rain and the rain in the headlights stay; snow keeps the cabin's 2 m; outside views and the game's own rain unchanged. Day streaks (2026-11-23, `vs_rain`): the drop's colour 1.4 to 1.1 of `effects.sky`, no brighter than the sky behind it: at 1.4 they drew white lines over the overcast sky and the trees, where photos of daytime rain show almost none; they still show against dark banks and the road, and the lamps' term is unchanged. Rain Luceram fly-by RMSE 0.009, cockpit 0.004, Sipirkakim chase 0.003, night Luceram 131 cockpit 0.0001, golden Sa Calobra under 0.0001, 31 byte-identical |
| `grass` | not in `all` (launcher "Grass by the road", Light or Dense; the reference shots take it): crossed cards of drawn grass blades over the green and straw ground within 40 m of the driveline (`grass.rs`), made on the GPU every frame from tiles baked about the eye (`grass/made.rs`, "Grass made on the GPU" below; until 2026-11-22 streamed by 8 m tile about the eye into 550 fixed tile meshes in 9 pools by card count, as the rest of this row tells), drawn within 118 m (`Lod::Close`), full within 50 m then halving every 25 m, flattened into the ground from 100 to 110 m; each tile holds 1.5x its density (by its nearest point) on 24 steps and the vertex shader shrinks each card by its rank against the density where it stands (`GRASS_THIN`), so the field glides instead of popping; no wind sway (removed 2026-11-29: the motion pass does not draw the grass, so the TAA smeared it; `grass::SWAY` stays as the placement margin). Tiles are made on a worker thread (the near 24 m on the frame itself, uploads capped; tiles ahead of the motion built early). Lit as a dense canopy (`GRASS_*` in `shader.wgsl`): tighter wrap, sky and sun shut out down the blades, a low sun more; the ground's computed sky occlusion, sky direction and bounce read back once at load (`Renderer::grass_light`). 580 chase 1080p scene 5.05 to 5.14 ms (+39k triangles), Gabiria fly-by 3.76 to 3.62 ms (-77k triangles); ~280 MB video memory (2026-10-30; ~540 MB since the reach below). Look (2026-10-30): cards 0.07 to 0.14 m (were 0.1 to 0.2), their foot lighter (`GRASS_BASE` 0.6, `GRASS_SUN_BASE` 0.4 to 0.6), so the field reads as a low meadow, not dark fur; the retail tufts toned to sit with it (`TUFT_TRANSMIT` 0.35). Snow shots unchanged (RMSE under 0.005). Retail tufts lit as our grass (2026-10-30): the stage's tufts and ferns take our grass's light (`GRASS_*`: wrap 0.3, sun and sky shut out down them, no warm tips), keep 0.4 of the sky's colour (`TUFT_SKY_TINT`: their grey-green textures read bluish), no dark-leaf lift, green leaves at most 0.09 linear (`TUFT_GREEN_MOST`, was 0.15; 580's lime ferns read as lit card). Their luma over our grass's in the same 48-pixel tiles: 580 Evo chase 2.4-2.5 to 1.2-1.3, 580 shot 3.7 to 1.5, 532 1.34 to 0.89, Gabiria's pale straw 2.1 to 1.9 (its texels sit in the snow test's range: a straw cap missed them, and moving the range changed Pian's snow tufts). Snow shots RMSE under 0.0035, night Sardian identical. The tile meshes not yet given a tile (no bounds, zeroed cards: 306 of 560 at the Luceram shot) drew their whole capacity in the main view and the mirrors until skipped (2026-10-31): scene 0.5-0.7 ms less (580 chase 5.09 to 4.59, Luceram rain fly-by 3.83 to 3.18), mirrors 0.45-1.0 ms less in the cockpit, the 34 shots byte-identical. Their zeroed vertices no longer go through the load's vertex prep (2026-10-31): all in one place, they made `foliage::with_plants`'s tree grouping quadratic; 580 load 28 to 22 s, the 34 shots 594 to 441 s, byte-identical. Tried and dropped: lighting our blades as upright on banks (no visible change; 580's dark bank is the hill's own shadow). Thatch (2026-10-30): with a field (`GRASS`) the ground under the grass is darker (0.82) and fuller in colour (1.1) by the grass's own test, slope and density by the eye's distance (`thatch` in `shader.wgsl`; not the 20 m band, so the near ground past it is thatched too), so its pale and pink texels no longer show between the blades; the blades brighter (`SHADE` 0.62 to 0.9), less saturated (`SATURATION` 1.15 to 0.85, `LUSH_SHARE` 0.25 to 0.15: lit, 580's came out at blue over green 0.26 against the ground's 0.63, now 0.37 against 0.57) and fuller (240, 180, 180, 140 blades a picture, were 170, 130, 130, 100; the same cards). Blades over the ground between them (median of 32 px tiles): 580 Evo chase 0.51 to 1.12 and 0.31 to 0.86, Gabiria fly-by 0.79 to 1.29, 532 0.48 to 0.90; the field's mean brightness 580 Evo +0.5% and -14%, 580 shot +8%, Gabiria +4%, 532 -8%. Snow shots unchanged; scene pass 580 19.8 ms and 532 11.8 ms both before and after. Reach (2026-10-31): full to 50 m (was 14), halving every 25 m (was 10), to 110 m (was 100); the tile meshes sized by their cards (a full 6400-card mesh for every tile in reach would be ~1.2 GB; sized on 580, 621, 532, 450, 417, 176 and 52, a few of the farthest at Odry 462's densest spot go without). Meshes never filled drew their whole capacity of zero-area cards (no bounds: never culled), about 0.5 to 2.4 M triangles a frame before: now they draw nothing until filled. Full density to 100 m measured 580 chase 29.4 to 39.0 ms a frame, 621 cockpit 12.5 to 29.4 ms (with the empty meshes still drawn); this reach, after the fix: scene pass 580 chase 20.1 to 21.0 ms, 621 cockpit 7.8 to 8.4, Odry chase 10.8 to 8.7, Gabiria fly-by 11.4 both. Streaming without pops (2026-11-18, `grass::Want`, `grown_cards`): patches of grass came and went 65-100 m out while driving (user). A tile's share changed with nearly every metre past 64 m, so tiles were built again all the time, and the slot picker took the smallest mesh that fit, often one holding a tile still in reach whose new share was not built yet: live on 41 (30 s, autopilot, M3 Pro window) tiles with grass in reach lost their mesh on 687 of ~1200 frames, 8.4 builds a frame. Now a tile is built 16 m ahead of its share (`LEAD`), again only 4 m before it runs short or when it holds 3 leads more than it needs, and keeps its mesh until its new share replaces it (no tile in reach gives up its mesh): none lost, 1.0 builds a frame. A tile's cards are ranked lowest first and each view draws only those the shader grows in its box (`GpuMesh::indices_seen_from`, by the box's nearest point), so a share held past the one needed costs memory only; still shots RMSE under 0.0003 against before (edge pixels: the cards' order), scene time within noise. |
| ~~`water`~~ (always on) | water flowing by its scroll (`water.wgsl`), fading into banks |
| `windscreen` | the windscreen seen from inside as glass: the pane (Fresnel loss, dust, specks, wiper scratches, water spots); no reflection of the cabin since 2026-12-03 ("Windscreen and wipers" above). Off: the frame as before |
| `wet` | the wet road, in wet and damp weather: a film and puddles over the ground whose `.col` surface takes them (tarmac 1, gravel and dirt 0.5), retail and community alike (user decision 2026-10-25; `puddles.rs`); BTB and converted stages too, on the road textures by their driveline (2026-11-18, `btb.md` "Drawing"). Screen-space reflections on the wet roads: +12 to 17 ms at 1080p; film alone +0.9 to 1.7 ms; load +0.2 s. Wet film (2026-10-28): the rays missed the car, so the film halves back to any crossing and `reach` judges it (`film` in `trace`); the far road takes the sky, the near road stays dark. 41O chase screen reflections 1.32 to 1.50 ms at 1080p. Loose roads (2026-10-28): the half-film road's film was a pale even sheet; its reflection now falls with the film's share, so the stones show through and puddles stand out (tarmac and dry byte-identical; 52O/21O chase screen reflections 1.46/1.67 to 1.14/1.37 ms). The rings were never on the film: they were in the puddles. Damp is a drying road: no puddles, rings or screen-space reflections, the film 0.4 of the wet one's, the ground soaked by half (41M dry 101, damp 68, wet 59 at 13:00; 460M 147 to 131; 45O 140 to 118). 41M +0.9 ms, 45O within noise; wet and additions off unchanged byte for byte (2026-10-26). Wet road edge (2026-10-28): the reflection and glint fade over the outer 0.1 to 0.8 m, frayed by noise (puddles and the road's darkness stay); mean distance 1.2 m on 41M, 0.3 m on Gabiria; damp and dry byte-identical. By texture (2026-10-28): a film triangle takes the share most film triangles of its texture have (Bois de Bie tags stretches of tarmac as gravel: 46000 `Gravel_Fine_Shallow_Wet` against 139000 `Tarmac_Coarse_Clean_Wet`); retail Fraizer Wells byte for byte, damp Gabiria RMSE 0.0003. Unnamed surface (2026-11-26): Gabiria's road has stretches on surface id 254, absent from the `MaterialManager` table, so they took no film (a hard edge across the wet road at night); a road triangle on an unnamed surface now takes its texture's share (by texture only; luceram night shot byte-identical, day Gabiria RMSE 0.004). Wet road look (2026-10-28, tarmac first): the film alone is darker and its reflection takes the asphalt's grain, its normal tilted by microrelief and rain's impacts, fading to the mean between 4 and 25 m. Tried and dropped: a 0.12 tilt (white sky blobs over the near road). Gravel nearly unchanged; dry, snow, night byte-identical. Flyby 1080p scene 1.72 to 1.80 ms, screen reflections 1.58 to 1.85 ms; cockpit within noise. Tarmac's even film (2026-10-28, user decision): where the film share is 1 there are no random puddles and only the hollows hold water, so the bumper and plate read in the road near the car. Rain rings on tarmac only in the hollows' water; the film shows fine splash specks instead. Round 2 roughens the normal at the grain in place of the 5 and 2 cm waves. The near road's olive cast is the green bank's reflection, kept. Gravel and dirt keep the film and puddles (52O chase RMSE 0.0000022); dry, damp, snow and night-dry byte-identical; Luceram fly-by within compiler noise (RMSE 0.00015). Puddles at the edge (2026-10-28): puddles now end 0.05 to 0.2 m from the edge, frayed as the film is; 52O chase RMSE 0.017, dry byte-identical. Wheel tracks (2026-10-28, loose roads only): the water lies in two tracks 1.5 m in from the road's edge, rims frayed by 7 cm stone noise; damp keeps its old spray. 52O chase scene 2.54 to 2.65 ms, screen reflections 1.69 to 1.74 ms; dry, damp, snow, night byte-identical, Luceram within compiler noise (RMSE 0.00015). Cost at 4K (2026-11-06, wet 127 chase): `wet_plus` 1.05 ms of the scene, `puddled` 0.9 of it; the edge's fray noise once a pixel (was three times) and the zero-share shapes skipped (stray puddles on tarmac, tracks and stones off loose roads): scene 6.70 to 6.51, screen reflections 2.90 to 2.81; B 5.82 to 5.64 and 1.82 to 1.70; exact (1080p shots RMSE 0 but a pixel). Tarmac by its water (2026-12-03, `TARMAC_*`, `drying_tarmac` in `water.wgsl`; replaces the stylised film's `TARMAC_SKY`, `NEAR`, `MOST`, `DARK`, `CONE`, `CONTRAST` and the hollows' 0.4): one water level (`Puddled::wet`) sets the soak (about half the dry albedo, Lekner and Dorf 1988), the roughness (0.72 dry to 0.1 standing) and the reflection, a dielectric's of that roughness in linear light (`environment_reflectance`, the sun's `ggx_sun`), so the road is dark looked down on and takes the sky toward the horizon; the rays' lobe is that roughness (`cone_of`), and only the hollows mirror. Damp tarmac is even, as its grip is (user decision 2026-12-03: drying patches read as grip changes; tried and dropped). Loose roads and dry byte-identical (dry Gabiria fly-by RMSE 0). Not measured: cost, the split trace above 1440 rows. Steep ground (2026-12-17, issue 21, `STEEP_FILM` in `water.wgsl`): retail and RSF stages have no driveline filter, so rock cuts that the collision calls tarmac took the full film and mirrored the sky (Joux Plane 7300 m² of film past 45 degrees, Bisanne 800; the BTB stages none); from 25 to 40 degrees by the vertex normal the film (reflection, glint, splashes) gives way to the ground's soak, in the screen reflections too. A part kept (0.35) still hazed the rock. Chase drives on 41, 42, 43, 44, 45, 46, 52 and BTB Ermita, wet and damp, byte-identical but a stone bank behind 45's road (RMSE 0.0003) |

Screen-space ambient occlusion (GTAO, 2026-11-25; `renderer/gtao.rs`, `gtao.wgsl`; after Jimenez et
al. 2016 and XeGTAO's slice set-up) replaced the contact shading's pass (`fs_contact` is gone, no switch left). Always
with the sun mask's passes. From the prepass's depth, at half size (normals rebuilt from it as `contact_light` does: the
prepass's are the cards' and crowns'): per texel 2 slices x 5 steps a side within 1.5 m (at most 64 px), noise by pixel
and frame (interleaved gradient, 16 phases), visibility^1.5; both are constants (`RADIUS`, `POWER`). Temporal: its own
history, not the TAA's (depth-aware 3x3 blur, then the last frame's result reprojected by its clip matrix, weighted by
view-distance likeness and clamped to the blur's mean +- 2 sigma so a moving car leaves no trail). The stage reads the
visibility with a bilateral upsample by view distance (`contact_at`; the texture holds visibility and distance,
Rg16Float), so a silhouette's far side takes none of the car's. On the sky's and bounce's light only, never the sun's.
Combined with the bake by `min(baked, screen)` (`combine_ao`): both see the same stage, so a product darkens it twice;
the min leaves open ground to the bake and shows the screen term only where it is darker (the car, crowd, grass roots).
Until 2026-12-15 only the crowns' occlusion went into the min and the sky the vertex sees was multiplied by it; now the
sky's term takes both (`own_light`, "Colour chart" below).
Positions are rebuilt as offsets from the eye (`gtao_offset`, by `GtaoRun::relative`, the clip space to the eye's offset
made in `f64`, 2026-12-03): rebuilt in world `f32` far out on a stage, a near face's millimetre steps rounded into a grid of
false occlusion (the bonnet view's paint: visibility 0.6-0.78 in a ~20 px dot grid, cut into the coat's reflection by
`specular_occlusion`; now smooth and lighter, the grid gone; chase shots RMSE <= 0.0017).
A pixel step's product under `NO_NORMAL` spans no face and takes an up normal; the limit was 1e-12, which a flat face nearer
than about 1.2 m at 1080p, 2.3 m at 4K, fell under (2026-12-25, now 1e-18, steps of 0.03 mm): doors at 0.6 visibility, and
bright stepped creases along the panels' edges. `contact_light` measures from the eye the same way since then.
The cabin keeps `contact_light` (0.2 m, strength 2.5, in the same pass). A triple screen's views each keep their own
history and last clip matrix (`GtaoHistory`, parked in `renderer/views.rs` like the TAA's). Evidence: +0.08-0.15 ms at
1080p, +0.13-0.27 ms at 1440p over the old contact pass (RX 9060 XT); against it, 10 reference shots RMSE 4.4-15 /255,
mean luma within 1, vegetation and the car's interior darker and more contrasted, no halo at the car's silhouette
against grass (532 chase), frame-to-frame luma change on the grass slope 12.3 against 12.7 (no added shimmer). Not done:
bent normals.

Motion blur (ours, experimental, 2026-11-11): `--enhance blur` (`Enhance::motion_blur`, not in `all`; the launcher's
"Motion blur", `motion_blur`, off by default and left alone by the presets), only with the TAA: the resolve writes into the blur's target (the output's size) and `motion_blur.wgsl`
gathers it along each pixel's blur vector into the post pass's scene. The velocity is the motion target's where z >
0.5 else the point from the reversed depth through the TAA's `view_to_prev` (as `previous_uv` finds it), times
`SHUTTER` 1/120 s over the frame time (0 past 0.1 s or without a previous frame; the shader takes 0 from the resolve's
`params.z` on a cut), centred and capped at `MOST` 0.05 of the output height; 11 taps with interleaved gradient noise,
each but the centre weighted by its own vector's length over the centre's, so the car and the cabin stay sharp and
bleed nothing. The frame's time step is worked out on its first view, so a triple screen's side views blur as the
centre does. Cost (Gabiria chase): 0.09 ms at 1080p, 0.38 ms at 4K. Off byte-identical (chase, cockpit RMSE 0).
Each view binds its own TAA's uniform (2026-11-25, `MotionBlur::bind` in `switch_view`): bound once, the triple
screen's other views blurred by the first view's `view_to_prev` (621 chase, triple: the centre smeared sideways, RMSE
0.041 against fixed; first frame and single-view shots byte-identical).

Grass levels (2026-11-21, user decision, `grass::Level`, `frame.grass`): the halving falloff (full to 50 m, half every
25 m, gone by 110 m) read as a front of grass moving with the car (user). The density became the level's share near
the eye, smoothly to none: Light 0.5 to 30 m, none by 80 m (`--enhance grass-light`); Dense 1.0 to 70 m, none by 150 m
(`grass`); `CLOSE_DISTANCE` 158 m (replaced 2026-11-22, below). Tile meshes per level (`Level::slots`: `SLOTS` x 0.75
and x 1.4; under 450 and 800 MB). Cost over grass off, 1080p offscreen `--frames 60` (cachy, quiet machine): Gabiria
fly-by old +0.38 ms, Dense +0.42, Light +0.26; 580 chase +0.66, +0.90, +0.40; Joux Verte chase +0.68, +0.81, +0.47.

Grass far off (2026-11-22, user goal "lots of grass, even in the distance"; `grass::Level::profile`, `Ring::update`,
`Want`, `thatch` in `shader.wgsl`): grass streamed in late and out just past the car (user). Measured on the user's
Joux Verte replay (main, Dense, chase): the 6400- and 5600-card meshes all held, 150-190 built tiles waiting for one,
37 of 85 grassy tiles 30-70 m ahead and 7 of 24 within 30 m without their share: the tiles behind kept the big meshes
until 158 m off, and the one worker built every bare tile again at each share step (~900 in reach at the shots).
- Profile: the level's share to `full` metres, then as one over the distance; the cards left widen as much (`grass_widen`,
  each card's half width in `Vertex::edge`, out along `uv1`) up to the level's most, so the field covers the ground as
  near; faded out over the last 35% of the reach (`FADE`). Light 0.5 to 20 m, 2x, none by 100 m; Dense 1.0 to 30 m,
  4x, none by 240 m; `CLOSE_DISTANCE` 248 m. Bounds padded for the widest card.
- Far ground: where the field stops covering it (`grass_cover`), grassy ground takes the field's look, `FIELD` brightness
  1.0 and saturation 1.15 of the ground's (blades and thatch against bare ground past the near field of six shots:
  luminance 0.91-1.09, median 0.99; saturation median 1.075; 1.08 left it 1.05, 1.15 extrapolated, not measured), out
  to the near ground's 600 m.
- Streaming: a tile behind the eye counts 3x its distance along the view (`BEHIND`, `camera::forward`); no more tiles
  with cards than meshes, nearest first; with none free a drawn tile takes the farthest tile's mesh more than 16 m
  farther; a leaving tile keeps its share; built again at the share 16 m or a quarter of its distance nearer, the nearer
  (`LEAD_SHARE`; a fixed 16 m rebuilt a tile ~16 times from the reach in); bare tiles remembered at their largest bare
  share; up to 4 worker threads (a quarter of the machine's), 32 jobs queued. `SLOTS` 54 of 6400 (Dense 76), 765 MB.
- Same replay, game 10-20 s, 960x540 video at 60 fps: grassy tiles short or without a mesh within 30 m none, 30-70 m 0-1
  of ~60, 70-150 m 3-8 of ~200, past that a few of ~170; ~10 builds a frame, ~2.2 ms each; ~620 of 659 meshes held.
- Cost, 4K `--frames 60` scene pass, two interleaved runs, main then this: 580 chase 8.9 / 8.5 ms, Gabiria fly-by 7.1 /
  7.2, Joux Verte chase 7.2 / 8.4 (+1.2: the widened cards' fill; anisotropic filtering of the stretched picture is half
  of it, off 6.46 / 7.15). Dense widening at most 2: Joux Verte 8.0; none: 7.07; reach 200: no change. Light, one run:
  580 7.98 / 7.98, Joux Verte 6.25 / 6.99 (at 3x to 120 m: 7.52). 1080p shots against main: near field unchanged, the
  field past 30 m smoother and fuller (RMSE under 0.006 on the RSF chase shots, fly-bys 0.02-0.05 from the high eye).
- Not done: the compact card format (one ~40-byte record a card for the ~376 bytes of four stage vertices and six
  indices, the meshes' memory the limit on a converted stage's grass everywhere); repeating the picture across a widened
  card instead of stretching it (the filtering cost); some of Joux Verte's full tiles reach `CAPACITY` (6400 cards,
  ground laid over ground) and are cut short.

For BTB tracks with `[ReRbrGrass]` and `whole_track=1`, `grass::Line::WholeTrack` gives zero distance
for the ground, occluders and tile density. The camera still sets the draw distance. The default stays
a 40 m corridor (`whole_track_keeps_grass_tiles_beyond_the_driveline_band`).

Grass made on the GPU (2026-11-22, `grass/made.rs`, `grass_made.wgsl`, `grass_cards.wgsl`; user goal "lots of grass,
even in the distance" without the cost): replaced the CPU's tile meshes (`Ring`, `SLOTS`, ranks and shares, 765 MB).
- Bake (CPU, once a tile, `Field::bake`): an 8 m tile in 64x64 cells of 12.5 cm (5 more past each side for the
  support): the top ground's height and normal; how likely a clump grows (grassy x the driveline's falloff x the
  profile's density over 48, 0 under `COVER`); its support (chamfer distance to the nearest cell under `COVER` less
  half a cell, to 0.69 m); hue, patch tallness and dryness, brightness, GrassFX profile; then 32x32 light cells
  (`Light::packed`). 80 KB; none where nothing grows. 1.4-1.7 ms a tile on up to 4 workers, within 24 m on the frame.
- Pool: Light 768, Dense 1536 tiles in one storage buffer (126 MB: a storage binding takes at most 128 MiB on radv;
  2048 failed validation). The tiles within reach + 8 m ranked by `seen` (behind the eye 3x), as many as the pool; a
  baked tile takes a free place or the farthest tile's more than 16 m farther (a tile no longer wanted first); 64
  uploads a frame. Joux Verte's grass everywhere fills it: the farthest, thin and fading, go without.
- Make (GPU, a compute pass for the main view; the mirrors' until 2026-12-17, below): the CPU culls the resident tiles by box and gives
  each `ceil(min(1, 1.5 x density at its nearest point) x 3072)` candidates; a workgroup a tile walks them (R2
  sequence, ranked by index, so a prefix is an even subset), keeps those ranked under 1.5x the density at their
  distance, under the cell's likelihood, whose footprint the cell's support holds and in view, and appends two cards (64
  B) through an atomic counter (1M); a second pass writes the indexed indirect draw's arguments.
- Draw: `vs_grass` expands a card's corners into the stage's `VertexIn` as the CPU's cards were, so shading, widening
  and thinning are unchanged; in the main view's prepass and colour pass; no sun shadow, no motion (as before).
- No grass in the mirrors (2026-12-17, user decision): on the 580 cockpit replay at 1440p, Ultra, it cost the mirrors'
  passes 0.15-0.2 ms of GPU and ~0.1 ms of CPU a frame and changed under 0.03% of the frame's pixels; their draw
  distance cut to 150 m saved 0.04 ms GPU and 0.08 CPU, 100 m 0.06-0.1 and 0.14 (not taken). The grass's one mesh has no vertices: the load's `world_box`, bakes and cubes leave it out.
- Look against the CPU path (18 reference shots, same band and profile): RMSE 0.014-0.064, the clumps' positions (a new
  sequence) and `world_box`, which the tile meshes' zero vertices had widened (the sun's world layer: 532's tree
  shadows); snow 0, night 0.0006. The chamfer support and the driveline distance by 4x4 cells move edge clumps only
  (RMSE 0.004-0.016).
- Cost, 4K `--frames 60 --profile` Dense, scene pass (+ the grass compute), CPU tiles to GPU at the same band and
  profile: Joux Verte chase 8.35 to 7.51 (+0.11) ms, 580 chase 8.50 to 7.78 (+0.10), Gabiria fly-by 7.23 to 6.99
  (+0.10).
- Road edge (TM_chevron, 2026-11-29): the cover map is 0.5 m a texel and read nearest, so its edge fell up to a texel
  short of the verge (probe: asphalt edge 4.43 m, cover from 5.1 m): a bare strip of ~0.7 m. `Cover::reaches` takes a
  cell as covered when a texel either side along x or z is (ground is only the grass-marked triangles, so the road
  itself stays bare). Support no longer cuts: a clump needs 0.3 of its reach and its odds ramp by smoothstep to the
  full reach (`grass_made.wgsl`), so density fades to the edge and leans over it. Retail, Crequy_2025: no visible change.
- Reach: band 40 m (was 20: the hillsides and meadows beyond the verges, Gabiria's slope over the spectators); Dense
  full to 40 m, widening to 5x, faded by 300 m (was 30 m, 4x, 240 m; `WIDEST` 5). Against band 20 alone (scene, cards):
  580 7.77 to 8.00 ms (205k to 402k), Gabiria 6.96 to 7.42 (78k to 261k), Joux Verte 7.49 to 7.25 (143k to 199k). Against
  main's CPU path (scene + compute): Joux Verte 8.35 to 7.39, 580 8.50 to 8.18, 621 cockpit 8.27 to 7.91, Pengonpohja
  (BTB) fly-by 6.07 to 6.37, Akina (AC) chase 8.77 to 9.20, Gabiria 7.23 to 7.68; the compute 0.14-0.36 ms (Akina 490k
  cards, Pengonpohja 471k).
- Streaming, Joux Verte replay (track_1428438, chase, game 10-30 s, 960x540 video): after the load 0-10 of the 1536
  wanted tiles missing (in flight), 2.7 bakes a frame, cards median 440k, most 740k.
- Not done: Light keeps Dense's card buffers; the pool's 128 MiB (two buffers, or fewer words a cell, would hold more
  tiles).
- No widening (2026-12-02, user: "no size changes, just gradually fill them in"; every stage, ours and converted):
  cards keep their size at any distance and only their number changes (the rank dither past the full distance), so
  the field no longer stretches and shrinks as the eye nears it. The reach is now per view (`Level::in_view`, the
  view's `frame.grass` and `Cull.profile`): no farther than a 0.12 m card spans 1.5 lines of a 1080-line view
  (`SPECK`), faded over its last 35%; chase at 65 degrees across 16:9 about 181 m, at most the level's 300 m. The
  ground's field look takes over as the cards go (`grass_cover` = the density's share). Shots against before
  (1080p): RSF and DiRT Rally unchanged (580, Gabiria, 621, Odry, Hafren: under 0.001 RMSE; their grass in view is
  within 60 m), Joux Verte 0.015 (its far slopes finer, no stretched streaks), Sa Calobra 0.0017. Replay videos
  (580, AC Thizy; before above after): unchanged near, the far verge band past ~80 m now ground; motion judged by the
  user, not measured. Cards made in the main view (`RERBR_GRASS_STATS`, game 10-16 s): 580 660-690k to 200-220k,
  Thizy 76-112k to 48-53k. Not done: the tiles still stream to the level's reach (most views stop far short of it).
- Reach by the view's lines, least fade band, 1-line specks (2026-12-07, #11; `Level::in_view` takes the target's
  render height, `Made::profile`/`make` and `write_frames`/`frame_uniforms`/`draw_scene` thread it: main
  `depth_size.1`, a mirror its own size, a cube its side): lines = max(height, 1080), reach no farther than a
  0.12 m card spans a line (`SPECK` = [0.12, 1.0]), fade from min(0.65 x reach, reach - 35 m) (`FADE_LEAST`),
  clamped at 0. The 5 reference shots move where grass is in view past the old reach (RMSE, what changed): Luceram
  cockpit 0.00097 (far bank gains cards), 621 cockpit 0.00025 (1 LSB over the frame), Joux chase 0.00022 (field
  edge gains cards), 580 chase 0.000055 and Gabiria chase 0.000040 (road-ahead verge gains cards). Light views at
  the 100 m cap unchanged. Reported case (Halenkovice 373, 14:00, at 9000, chase FOV 90): 1440p reach 76.8 to
  153.6 m, fade 49.9 to 99.8 (debug print), RMSE 0.00396; 1080p reach 76.8 to 115.2 m, fade 49.9 to 74.9, RMSE
  0.00390. `a_view_ends_the_field_where_its_cards_become_specks` extended (60 degrees high 112.2 m, 2160 lines
  twice, 720 same as 1080, 65-degree chase about 181 m fading from 65%, 80 degrees high least band 77.2 m from
  42.2 m, Light at 100 m from 65 m).

Converted stages' grass dithered (2026-11-24, user report and pick; `grass_dithered` in `shader.wgsl`, `Level::profile`):
CSP and DiRT Rally atlas cards (kinds 2 to 4) were squashed as they grew in (height by `grass_grown`, the picture's uv
fixed), so tufts visibly rose and sank while driving. They now keep their height and are discarded by a screen dither
(interleaved gradient noise, `dither`) against the same share, in the colour pass and the prepass; the phase
(`frame.enhance.w`) steps a frame under TAA in the main view, still elsewhere. Their profile stays full `FX_FULL` (1.5)
farther out (Dense 60 m, Light 30 m), so the thinning starts farther off; ours (kind 1) unchanged. Still shots (Sa
Calobra fly-by, Akina chase, DiRT Rally Finland and Greece chase at 2500) RMSE 0.003-0.007, Sa Calobra 0.045 (the car's
place differs); no dither visible in stills. Motion not captured (the viewer's `--video` needs a matching replay).
Widening past the full distance still stretches the pictures.
Our cards (kind 1) dithered too (2026-11-25, user report "grass resizing while driving" and pick): they rose out of
the ground and sank as the eye moved (each a fixed rank, full where the density at its distance is above it, none at
`GRASS_MARGIN` times it: Dense 40-60 m for the last third, Light from 20 m). They now keep their height and take the
same dither (`grass_dithered` for kinds 1 to 4); profile unchanged. Shaders validate; no captures or motion check yet.
One profile for every stage (2026-11-25, user decision): ours took the converted stages' full distance (`FX_FULL`
gone): Light 0.5 to 30 m, 2x, none by 100 m; Dense 1.0 to 60 m, 5x, none by 300 m. More cards grow 40-200 m out
(about 1.5x past 60 m); cost and card counts not measured.

Dense grass in a screenshot (2026-11-11, `Renderer::wait_for_grass`): `viewer --screenshot` waits for the worker's
tiles before its frame. One frame held only the tiles built on it (within `SYNC_DISTANCE`, 24 m), so every
reference shot showed a bare hillside past that where a drive has the field to 110 m (580 chase, the bank to the
right). A repeat render is byte-identical; the window and the videos stream as before.

Dense grass on converted stages with GrassFX (2026-11-19, `grass::add`, `Fx`): where a BTB stage's `settings.ini` has
`[ReRbrGrass]` and a draw carries `DrawState::grass` (`ReRbrGrass=1`), the field takes only those draws (no ground-mark,
collision or colour test) and places grass where the sharp texel's linear luminance is in `luminance`; with the track's
atlas the cards' pictures are its pieces (`Fx::piece`, width by the piece's aspect), the atlas drawn grey with mips and
coverage rebuilt (`grey_atlas`), else our blades. Sa Calobra down, rock view 1600x900, 07:35: scene pass 1.12 to 1.55 ms
(drawn triangles 351k to 705k: the terrain is now grass ground); retail 41M and a converted stage without `[GRASS_FX]`
byte-identical to main.

Dense grass placement and size (2026-11-10):

- Placement uses unblurred blended textures before vertex tint, with grassiness at least 0.5 at the root and eight
  points around it, at least 12 cm away and enough for the cards, lean and wind. Samples across a triangle edge
  take the neighbouring ground through the existing tile lookup (`Field::vegetation`, `supported`; tests cover
  tinted pavement, narrow green cracks and grass/pavement seams). Tint and blurred colour still colour the blades.
- A candidate triangle's centre must be within 10 cm of collision ground where there is collision under it,
  excluding elevated props (`grass::add`); ground with none under it (a converted stage past its 25 m collision
  corridor) is marked and taken since 2026-11-21 (`puddles::mark_ground`). Collision tarmac alone cannot exclude
  grass: Helette 580's grassy `Route_O.dds` shoulders also lie on tarmac-labelled collision (installed-stage
  diagnostic, dry/new).
- Final caps after patch and kind scaling: ordinary grass 14 cm, seed heads 20 cm, card width 20 cm (`MAX_HEIGHT`,
  `MAX_WIDTH`; grassy road-shoulder fixture). Previously the 7–14 cm base reached 39.9 cm tall and 63.84 cm wide.
- Golden-hour chase captures at 1080p: Helette 580, Gabiria 450 and Wythop 532 keep their verges with shorter
  tufts, RMSE 0.0135/0.0225/0.0335 against the prior placement (`scripts/render-shots.py`, same GPU and build inputs).

Grass detector (2026-11-21, `grass::add`, `vegetation`, `prior`): the green test alone missed straw, olive and
sun-dried meadows (Gabiria's hillside, Bareyo's fields). A ground point is now grassy at
`max(green, prior x vegetation)`:

- Vegetation reads the texture blurred over a 0.6 m patch (`PATCH`, in texels by the texture's world size from its
  triangles' uv spans, 1 to 24): hue 32-38 degrees and up (yellow to green, not blue-over-green), saturation over
  0.10-0.18, not near black. Unblurred, Gabiria's 7 cm texels left a speckle; a fixed 12-texel blur ran Bareyo's
  gravel lane into its fields.
- The prior (0 to 1) is how likely the triangle is grass: the mean of its own collision class (`CLASS_PRIOR`: grass
  1, rough 0.85, dirt 0.3, other or none 0.5, gravel and tarmac 0) and its texture's, which is the mean of the
  texture's area-weighted collision class and its name (`GRASS_WORDS` 1, `BARE_WORDS` 0, else the collision value).
  Road-mesh triangles get 0: Kinamba Yala draws its road with `Grass01.dds` over grass collision.
- The shader's `thatch` runs the same test, with the prior in the ground vertex's mark (`GROUND_MARK - prior`).
  Textures stay in display values on both sides.
- Strips along the driveline (`examples/grass_strip.rs STAGE OUT [--truth]`, 0.1 m/px, +-20 m; with `--truth`,
  against a converted stage's GrassFX draws): grass share 19 to 64% on Gabiria 450, 24 to 50% on Bareyo (stone
  banks, the lane and ruts stay bare), 67 to 73-77% on Helette; Pikes Peak, Cercados and Ypsonas near 0. Reference
  shots against main: Gabiria fly-by RMSE 0.046, 532 0.042, Pengonpohja 0.031, Falstone 0.019, 580 unchanged,
  GrassFX stages under 0.0004, Nordschleife (no GrassFX) 0.0066 with its verge as full.
- Open: converted AC stages' terrain colour maps are dark and coarse (3-6 m texels), so colour says little there;
  against GrassFX the detector ran from precision 86 / recall 68 (Roure) to 15 / 9 (St Jean). Those stages keep
  GrassFX. Gunma (no GrassFX) gets its verges, but its large olive terrain is not BTB ground (`btb::on_ground`
  with the collision corridor; `notes/btb.md`).

Scanned surfaces removed (user decision 2026-11-02): `asphalt`, `gravel`, `snow` and `ground` (Poly Haven scans over
the roads, snow and off-road ground; launcher "Surfaces") did not look right on every stage. The road and ground marks
stay for the grass field (`Stage::mark_surfaces`). Whether the ground is snow
(`Stage::snow_ground`: the snow light, the crowd's winter clothes) is decided without the grass too since 2026-12-27
(`Stage::find_snow`, where the stage's folder does not say it is snow).

Lighting, in pieces (each measured on its own before the merge):

- Sky: Hillaire sky, aerial perspective, height fog, light shafts; the tables are stored once per sky
  change, in linear light since 2026-12-18 (before in display colours: same frame within 1/255, 2026-10-20); under a clear sky the ground haze hides 70% no nearer than 18.8, 17.4 (overcast) or
  4.0 km (visibility 47, 43, 10 km; 7.7, 4.6, 2.3 km before 2026-12-19, 2026-10-27), the day's mist 95% at 61 km.
- Probes, occlusion, bounce, contact: reflection probes (`renderer/probes.rs`) along the driveline replace both
  per-frame cubes (headless 117 to 256 probes in 0.44 to 1.43 s, up to 67 MB). 41M 1080p drawn only 21.4 to 20.3 ms
  wet, 10.3 to 8.2 ms dry; additions off unchanged byte for byte (2026-10-25). Ambient occlusion from the stage's
  geometry at load (`sky_occlusion.rs`; 0.1 s on 41M, 0.5 s on Semetin, 2026-10-23): unlike the bake's `sky_share`,
  the computed one holds no sun shadows. With it the stage's light is ours (`own_light`): the sky 0.56 of it times
  the sky seen, the sun 0.79 by its facing past the cascades, so a shadow is the sky's light alone; the bake gives
  only the hue. Every stage within about 10% of the bake-driven frame's brightness; the weak fits and the unbaked
  gain the sun's modelling, dusk at -3 degrees the twilight sky's light (45O mean 15 to 24 of 255). The light off the
  stage (`bounce.rs`): drawn once at load (no running time of day, 2026-10-25); 0.1 to 0.4 s (Semetin), the bake
  0.1-0.5 to 0.2-0.9 s. Below the horizon, then also above (2026-10-26): Valstagna's shaded cliff +20% (41.6 to 49.9
  of 255). Tried and dropped: light through the leaves (nothing visible at 3x sun). Partly shaded places brighter
  (42O chase +38% mean, 460M +19%, 176M +13%), frame time within noise. With additions off the frame moved by up to
  14 of 255 on 88 pixels of 41M's two characters, unexplained. Contact shading (since 2026-11-25 the GTAO below): half
  size, on the sky's and bounce's light only; the old pass +0.4 to 0.8 ms over the mask alone (2026-10-25; full size +2
  to 3 ms). Reflections group (user
  decision 2026-11-25, `Enhance::reflection_rate` and `reflection_scale`; before, `Detail::Ultra` and `SURROUNDINGS_EVERY`): the surroundings cube
  takes a face every 1, 2 or 3 frames at 128, 192 or 256 texels for 50, 75 or 100 %, the probes baked at the cube's side, `CUBE_SHIFT` its
  `log2(side / 128)`, the paint mirrors it in the cockpit at 100 %, and the wet screen-space reflections trace at full size (split
  above 1440 rows, 2026-11-06) at 100 %, else at half size. Rate 1 at 100 % is the old Ultra (2026-10-27), rate 3 at 50 % the old High. 41M 1440p: dry +0.05 ms, wet screen reflections 1.75 to 3.4 ms; High
  byte for byte (6 scenes). Sky domes (`sky_dome.rs`): a world sky face over the stage's middle casts into neither
  the sky's occlusion nor the cascades (39 of 659 readable community variants, e.g. 519, 580); as a caster it left 519 and
  580 black. The dome is not drawn at all (user decision; 2026-10-27).
  Probe transitions (2026-11-10, `shader.wgsl::surrounding`): bilinear between the 32 m grid's cell centres, each
  naming its nearest probe, clamped at the grid's edge. The former cell seed plus its two route neighbours switched
  between disjoint pairs on folded tracks. Nordschleife's 256 probes, 81.5 m apart over 20.8 km: fixed 16:58,
  light cloud, Ultra captures across 20 cm at the start/finish and near 12.20 and 12.22 km reduce reflection-sample
  jumps from 76, 25 and 28/255 to 0, 0 and 1/255. Cube count and bake unchanged; four cube reads instead of two.
  Probe levels (2026-11-18, `probes::Grid`, `shader.wgsl::cell_probe`): a cell holds the nearest probe of each pass of
  the route within reach (up to 4), a corner takes another pass's only when it is over 4 m closer in height. Simulated
  on the 41 player stages, points whose blended probes sit over 8 m off the car's height: Irohazaka 176 to 0 of 2024,
  St Laurent 103 to 0, Sa Calobra 20 to 0, Joux Verte SS7 2024 321 to 42 (88 m spacing), Nordschleife and Ventoux 0.
  Seen, it hardly matters: on Sa Calobra (dry, 13:00) before/after differ at most 0.28% RMSE (cockpit, 6.8 km), byte
  for byte elsewhere, where the route passes 7.4 m over itself (9.44 and 9.58 km) included; even probe 0 (9 km off, 600 m
  lower) everywhere moves the chase frame 0.17%, the cockpit 1.7%. The probes reach the car only blurred and clamped
  (`surroundings`); by day its paint mirrors the per-frame cube, wet asphalt the sky.
- POC `render/poc-gtao-specular` (not merged, 2026-11-26): the GTAO visibility also cuts the wet road's probe reflection
  (`wet_plus`) and `rough_dielectric` (dry sheen, road polish) by `specular_occlusion(combine_ao(baked, screen))`; the
  car's body already took it through `visible`. Visible only at the car's contact line and puddle edges: RMSE 0.2-0.95
  /255 on 5 shots; scene +0.03 ms (2.33 to 2.36, 1080p wet Luceram), the texture is already read.
- Specular occlusion (ours, 2026-11-25, `specular_occlusion` in `shader.wgsl`, Lagarde 2014): the car's coat and
  finishes take it from the body's occlusion (`visible`, which cut them linearly before), the wet road's probe
  reflection from `1 - car_contact` (the probes hold no car, so the road under it mirrored the open sky; the stage's
  occlusion left out there, as the probes hold the trees and it darkened forest puddles); the road's `rough_dielectric`
  already had it. No extra pass or sample. Rain Luceram GC8 low chase RMSE 2.4/255 (under the car), reference shots
  0.1-0.7, cockpits unchanged. Tried and dropped: GGX energy compensation (`1 + F0 (1/(A+B) - 1)`, Karis's fit) on the
  coat and rims: the car has no rough metal (rims `RIM_METAL` at roughness 0.3, coat 0.07), gains 1.002-1.11, RMSE
  under 0.12.
- Tried and dropped (proofs of concept, 2026-11-26, branches deleted):
  - Froxel volume for the fog, shafts and beams (compute passes into a 3D grid, read by a quarter-size pass): the same
    look as the march (RMSE 0.1-0.7% day fog, 2.6-2.8% heavy night fog, at tree edges), 0.12-0.16 ms at 80x45x64 and
    0.35-0.53 ms at 160x90x64 against 0.20-0.25 ms for the march at 1080p. It only pays off as one medium (fog as
    `scene*T + S`, dust splatted in), which needs hooks in `fogged` and every lit pass.
  - LTC area lights for the lamps on the wet road (Heitz's table, BSD-2; lamp sizes had no data): street-lamp streaks
    softer and longer, but the headlights turned the wet road white even at 0.3 gain; +0.3 to 0.4 ms (scene 5.2 to
    5.5 ms, wet Sardian night).
  - Glints on snow (hash grid of 2 cm crystals, world-fixed): the reference snow shots are overcast, so none show; clear
    sky gives sparse sparkles within 10-15 m (the far ground has no snow tag), +0.06 ms; night beam glints invisible.
  - Clock-following SH light: the term is about 1-1.5/255. Ray-traced wet-road reflections: parked, instanced meshes
    and the car are not in the structures (earlier `archive/ray-tracing`: RT sky and bounce change the frame 0.4-1.6/255
    against the bake).
- Sun: cascades and a far layer to 1 km in place of the baked light maps, leaf translucency (`sun.rs`,
  `foliage.rs`); the characters cast into the cascades, and the car's body and the characters take them (the car
  stays out, its own map shadows it). A plant taller than grass is a crown (`trees`: the retail trees are three wings
  about 120 degrees apart); its cards take their sun from the crown (Beer-Lambert out of its
  ellipsoid). 41M 1080p drawn only 3.93 to 4.11 ms. Tried and dropped (2026-10-26): per-tree tint (snow firs turned
  brown on 10O), leaf-gradient normals, per-pixel crown normals (slight), turned card copies (square tops, darker),
  interior transmission (lost the backlit glow). Vegetation look (2026-10-28; `tuft_*` in `shader.wgsl`, `foliage::with_plants`):
  grass, low bushes and shrub crowns get bent normals, wrapped sun with transmission, foot occlusion and a straw tint
  on pale textures (retail tufts read bluish under the blue sky); gab-lit 1.9% RMSE, additions off identical. Each piece's cut-out test runs once a piece over a summed-area
  table: Semetin's load 7.4 to 2.3 s, 41M 1.08 to 0.67 s, frames identical (2026-10-25). Structures in the community
  stages' own atlases (2026-11-01, `foliage::Marks`): a piece up to 9 m whose part of the texture, read at 1024 texels,
  has few gaps and is not green, or straight edges, is not a plant; people, signs, fences, poles, buildings and
  vehicles share the atlases with the trees, and names alone (`STRUCTURES`) caught 31% of them (4% by use). A tree
  fitted to 1391 hand-labelled community pieces (768 drawn by use): with the names 95% caught, 1% of plants taken (0.3% by
  use), cross-validated by texture 93% and 3%; 192 pieces of unseen textures: 90% of those it calls structures are,
  98% of those it calls plants are. Misses: chain-link and wire (mostly named), bare twigs and dry stalks. At 256
  texels the gaps do not show (9% of plants taken). Retail atlases (tiny dry plants, cacti) failed it: only a stage's
  own textures take it, retail stages unchanged. 394's plant pass +1 s of one thread. 34 shots: 7
  byte-identical (retail 52 among them), the rest within 0.8% RMSE. Its cost (2026-11-25): 580's load spent 57-63 s
  (its pieces' 76 799 parts, 26 871 unlike once placed within one copy of the texture, 13.4 G texels; `foliage::plants`
  345 s on one thread). Parts kept by their place within one copy and made once across threads, the straight runs read
  from running sums, the areas joined by row runs: 4.2 G texels, `plants` 58 s, the viewer's mesh prepare 63.6 to
  10.5 s, its load 74 to 23 s; marks equal to the texel-by-texel count (`marks_match_the_texel_by_texel_count`), 580,
  Odry, Luceram, Semetin, 621 and Gabiria shots byte-identical. The marks are kept on disk between loads (2026-11-25,
  `foliage::use_cache`, `viewer --cache`; the launcher passes `<files folder>/cache`): a file per texture by the
  SHA-256 of its tested texels, 25 bytes a part, written again only when a load made new ones; 580 670 KB in 36 files, its mesh
  prepare 9.4 to 0.9 s and load 21 to 11.5 s on a load seen before, screenshot byte-identical without, cold and warm.
  Pieces lying flat are no plants (2026-11-18,
  `foliage::FLAT`: no face steeper than about 26 degrees): a converted AC stage's road paint, cut out, was faded
  edge-on and vanished under `lighting` (Riudecanyes, before/after shots); retail stages not re-shot. The edge-on fade is gone for every stage (2026-11-18, user): converted AC hedges and fences are modelled planes along the road, and faded by the angle they came and went as the car passed (Crequy 2025 at 2.3 km, replay re-rendered with `lighting` off: steady). The main view's sun shadow is worked out once per
  pixel before the stage is shaded (PCSS, 3x3 blocker search). Semetin 5.39 to 6.06 ms at 1920x1080 (41M similar,
  2026-10-25). The prepass's normals go to an `Rgb10a2Unorm` target of their own: the prepass 1.0 to 0.52 ms at 1440p
  (4K similar); with TAA, frames differ on 0.3-1% of pixels, mostly by 1/255, dusk and night byte-identical. The first
  cascade's depth range per 4x4 texels (`ShadowRange::sun`, 0.035 ms per frame) lets the mask skip where every texel
  is before or behind the point: frames byte-identical, the mask up to 4x faster (dusk 1.7 to 0.4 ms; 25O, 41M
  similar, 45O unchanged). The main view draws the lit opaque draws before the other stage draws: frames
  byte-identical on 45O and 41M, scene 1440p ~0.2 ms faster (45O chase 2.23 to 2.02 ms; 2026-10-26). `Detail::Ultra`
  (with `lighting`): the maps at 4096 texels instead of 2048 (400 MB of depth instead of 100), so foliage and trunk
  shadows on the road are cleaner; the far layer's texel 0.5 m. 1440p 25O, cascades 0.55-0.6 to 1.4-2.5 ms (+0.9 to +1.9;
  3072: +0.5), scene within the GPU's noise; `High` byte-identical to before (25O, 41M, 45O dusk and night). Tried and dropped: no alpha sample in the prepass for opaque draws and no `world_lit` where the
  cascades reach in full (2026-10-26; the whole sun term, `own_sun_seen` apart from the car, under 0.03 ms); the same reordering for every opaque
  non-prepassed world draw (no gain); single shading terms (each 0.1 ms or less, 48-72 VGPRs, no spills); far layer
  to 2.5 km (2026-10-27; +0.1 ms, nothing more seen); contact shading at full size (+0.1 to 0.2 ms, edge pixels only).
  Fewer casters (2026-10-30, `--profile` times each layer): the far layer is drawn again only after 50 m of travel
  or a change of light or size (`sun::FarDrawn`); the grass's tiles (`Lod::Close`) go into no layer and no cube; the
  backdrop's meshes are culled by each map's sides. 1080p Ultra, 580 chase: sun maps 7.36 to 3.92 ms, surroundings
  cube 0.82 to 0.52, CPU drawn-only 15.4 to 12.2; Gabiria fly-by 3.83 to 1.64. What is left is cut-out fill at 4096
  (cascades 0.5/1.5/1.7 ms; 0.2/0.3/0.3 without cut-outs). Frames differ only in the paint's cube (no grass) and the
  asphalt. Tried and dropped: cut-out casters sorted front to back (no gain).
- Cut-out alpha by footprint (2026-11-26, user's call, `fs_sun`, `SUN_ALPHA_FINER`): read 3 levels finer than the map
  texel's footprint, one level, not mip 0 (the upscaled foliage scattered over each texel). 1080p cockpit, all sun
  maps: DiRT Ouninpohja 3.84 to 1.64 ms (cascade 2 3.09 to 0.95), AC Nordschleife 1.35 to 0.95, RSF 450 and BTB same.
  At the footprint itself (1.19 ms) the crowns lost their sun-dapple; the implicit level's anisotropy cost more on RSF.
  Shots: forest ones RMSE up to 0.012, the rest under 0.006. The mirrors then drew only the rain's near layer (the far one's drops are under a
  pixel there): 4K Luceram rain cockpit mirrors 0.91 to 0.72 ms, the mirror images unchanged to the eye (2026-10-30).
- Third cascade coarse on Ultra (2026-11-18, `sun::COARSE`, `Quality::drawn`): drawn at 2048 into its own depth
  texture and copied up 2x2 into its 4096 layer (`fs_coarse`), its texel (and so the readers' normal offset) and
  snapping the 2048 ones, so the readers are unchanged. 1080p, its turn's pass: Ermita chase 9.5 to 3.7 ms, cockpit
  5.8 to 2.6, Pine chase 4.1 to 2.35; shots RMSE 0.004 at most, the change only 45 m out and not seen. `High` the same
  code path as before.
- Cascades in turn (2026-11-06, `sun::CascadesDrawn`, `sun::TURNS`): the first every frame, the second every 2nd, the
  third every 4th between the second's (tried every 4th and 8th, 2026-12-03: 0.03-0.15 ms a frame less at 1080p, the
  first cascade being most of the cost, for the characters' and the helicopter's shadows there 3 and 7 frames late;
  dropped. A static-caster cache would save at most ~0.3 ms and needs a scrolled clipmap for the first); between turns a cascade is read through the matrix it was drawn with while its
  slice's 12 points (corners, near ones also at the near distance) lie 4 texels inside it, else drawn again (cuts, light
  or size changes). Driving at 60 fps (`--sequence 40 --sequence-step 12`, 127 and 580 chase) every kept frame held.
  4K offscreen Ultra, RX 9060 XT, median of 3: cascades and lamp shadow 127 chase 2.46 to 1.18 ms, 127 cockpit 2.50 to
  1.21, 450 rain cockpit 2.13 to 1.04, 580 sunny chase 1.68 to 0.84, 450 sunny cockpit 3.04 to 1.47; CPU span 0.5-1.4 to
  0.2-0.6, the wait for them 0.8-1.6 to 0.45-1.15. Shots byte-identical (a screenshot draws its cascades fresh); the
  driving sequences against before RMSE 0.0001-0.0006 per frame (leaf flecks at 16x, no seams). Offscreen frame change
  580 chase 0.41 to 0.58 ms mean (the turns' uneven cost). Tried and dropped: the first cascade every 2nd frame (held
  the view, but the chase car came out darker: parts of it cast into that cascade and shaded it a frame late). The first
  cascade's depth ranges (`ShadowRange::sun`) cost 0.21 ms a frame at 4096 (reading the layer); caster culling by the
  view's slice cannot be exact: the surroundings and reflection cubes and the mirrors read the cascades all round.
- Held cascades (2026-12-17, `sun::CascadesDrawn::due`, `shadows::Movers`): a cascade is drawn again only when its
  slice leaves it (cuts, light or size changes) or, on its turn, when a caster that moved, was shown or hidden since the
  last frame was or is in it (`MeshGrid::touch`); the turns alone no longer redraw it. The sphere fit holds the slice
  for metres. 580 drive replayed offscreen (`--video-span 60,120`, 1440p Ultra, RX 9060 XT): cascades and lamp shadow
  1.31 to 0.74 ms GPU mean (chase), 1.33 to 0.74 (cockpit); GPU frame 12.44 to 11.53, 13.70 to 13.24; their CPU span
  (shadow thread) 0.49 to 0.26. Layers drawn per frame 1, 1/2, 1/4 to 0.56, 0.29, 0.17 (chase); the first's redraws are
  the swaying chase camera and the crew or car mesh that casts (set on about 1 frame in 6, drawn fresh as before).
  Video frames against before: under 0.008% of pixels more than 10% apart, scattered (compression).
- Still casters apart (2026-12-24, `sun::Due`, `sun::Onto`, `CascadesDrawn::repaint`): in a cascade that something moves in (a
  spectator, the tape in the wind) the casters that never moved (`MeshGrid::moves`) are drawn once into a map of their own;
  on the cascade's turn that map comes back where the moving ones were last drawn (a rectangle each, `fs_still`) and they
  alone are drawn again. The maps (as large as the cascades: 144 MB on Ultra) are made when the first caster moves. Before, one
  person by the road drew the whole wood again: the user's drive on Theux 4.6 to 5.1 ms a frame past the crowds, 3.5 to 4 past
  the tape, 0.2 elsewhere (3440x1440 Ultra). Its replay at the crowd (offscreen clocks): 9.1-9.7 to 1.0-1.6 ms, over 3 s 4.55 to
  1.17. Exact: 31 replay frames identical to the maps drawn whole; a held cascade now keeps its matrix while a caster moves in it
  (it was fitted anew each time), so the mirrors, which read it behind the car, show other edges of its reach there.
- Open: the mirrors show a sunlit band with straight edges across a shaded road just behind the car, where the first cascade ends
  (Theux replay, 72 s; before and after the change above). `sun_point` picks the cascade by the distance alone: behind the car it
  takes the first, whose map is fitted to the view ahead, and a point outside its map counts as lit. Not tried: the next
  cascade there.
- Cascade blend (2026-12-14, `CASCADE_BLEND` in `shader.wgsl`, `mask_sun`): the main view's mask fades the last 20% of
  each cascade's reach (11.2-14, 36-45, 120-150 m) into the next layer, as the common engines' cascade transition, so the
  first cascade's soft penumbrae and leaf flecks no longer turn into the second's hard texel-filtered edges at a line
  14 m about the eye that moves with the car (user: shadows changing a little ahead of the car). The other readers
  (`sun_lit` without the mask, the car's and crowns' lookups) pick one layer as before. DR2 Spain 01 start 1440p Ultra,
  alternated x3: scene 6.36-6.56 ms before, 6.35-6.38 after; the start views' frames change only in the bands.
- Clouds: the main view's clouds are volumetric (`renderer/cloud_volume.rs`, `cloud_volume.wgsl`; by night lit by the
  moon) and the game's cloud faces are not drawn (2026-10-25). The layer's kind by the cover: clear cumulus 1.2 km up
  under cirrus, partly 2.2 km thick, light stratocumulus 1.1 km up, overcast a closed deck 0.9 km up. A sunlit layer's
  shape is cut at most at 0.65 of its weather, the weather's threshold lowered to keep the cover (cut at the full
  weather they stood as flat-topped columns, 2026-10-27). Each section has its own field start and wind direction; the
  clouds stand still (user decision 2026-12-03: no drift, no change of shape over time). About 0.7
  to 0.8 ms on a 1080p open sky before the cache below; additions off and all but the clouds unchanged byte for byte. With the volume shown
  the ground's shadows come from the volume itself (a 512² R8 map over 8 km about the eye, `cloud_volume::shadow`,
  2026-10-27; since 2026-12-03 drawn again only when the eye is 1 km from its middle). Overcast, night, and additions off byte-identical; 1440p scene medians within
  noise of before. The shadow march passes the height within the layer, 0.1 to 0.9 at its five samples, to
  `volume_density` (2026-11-10): adding the layer base before normalizing had put every clear and light-cloud sample
  above 1, so those presets cast no shadows. Nordschleife at 13:00, light cloud: open ground 0, cloud shade 253 to
  254/255 in the raw shadow diagnostic.
  Cached panorama (2026-12-03, trial branch `render/static-shadows-clouds`, `CloudVolume::update`, `draw`): the clouds are marched
  once from an anchor (the eye) into a 2048² octahedral panorama of the upper sky (`PANORAMA_SIZE`, about 23 texels a
  degree at the horizon, as the old half-size march at 4K) and the 256² dome, 8 marches a texel (`VOLUME_MARCHES`, the
  starts evenly apart), which every view samples by direction; no history, depth or per-view state. Marched again when
  the sun, cover or the day's light change (`Key`: the sun does not move during a drive, the clock is set once), and
  when the eye has gone 1 km across or 100 m up or down from the anchor: then into the second panorama a band of 128
  rows a frame (16 frames), faded in over 60 frames (`frame.clouds.y`). The layer's base stays over the first anchor's
  ground (the world-fixed layer, so the shadow map stays put) until the eye climbs half the base. The weather map is
  drawn with each march. 1080p: the clouds' passes 0.11-0.50 ms a frame to none. Pictures `/tmp/night/static/`: rain,
  night and fog within RMSE 0.006 of before, forest 580's sunny chase within 0.003 of the clouds standing still alone.
  `update` runs before the main view's uniforms: drawn later in the frame, the first frame's uniforms had no shadow map
  (`shadow_params` zero), the meter snapped to that sunlit ground, and a still frame (time standing, `step` 0) never
  adapts again (luma 124 to 100 on 580).
  The 36 reference shots with the probe blend held fixed (2026-11-10): cloud shadows alone leave 24 pixel-identical,
  change seven by more than 1/255 RMS and five by less. Largest: Falstone 27.90, Pengonpohja 27.69, Sipirkakim
  26.88/255; direct warm light and sun shafts fall in cloud shade, with exposure sometimes lifting the sky. All four
  night views pixel-identical. The gallery is regenerated with both lighting fixes.
  Reference-shot choices (2026-11-10): Pengonpohja's quattro fly-by uses Partly cloudy at 18:00 with wet roads and
  no rain; Comb I's Yaris fly-by uses Clear at 05:45, sun 5.8 degrees up, for warm side light and backlit dust.
- Metering the ground, and the sunny offset by the sunlit ground (2026-11-20, `post.wgsl` `cs_histogram`, `cs_meter`,
  `post::Sunlit`): the sky's points count `SKY_WEIGHT` (a quarter) of the ground's, as a camera's matrix metering; and
  `SUN_EXPOSURE` (1.5 stops down on a sunny day) is taken times the share of the ground points in view the clouds' shadow
  map leaves sunlit (each point's world position from the depth), so a view in a cloud's shadow is exposed for the
  cloud's light. Before, a view in a cloud's shadow kept the sunny offset and a third of the frame in bright cloud
  pulled the ground down: Joux Verte, broken cloud, the view pitched up: ground luma median 17 to 63 (the CSP shot 68),
  sky 134 to 203; the shot view 46 to 80; clear and sunlit 50 to 53. Retail 13:00 start views (luma p5/p50/p95): 41_M
  clear, partly, broken unchanged (RMSE 0 to 0.05); 54_E clear 4/55/157 to 5/58/162, partly 5/58/131 to 14/98/189
  (its view in cloud shadow), broken 5/60/135 to 14/99/191; 10_O (half the frame hazy sky) 31/74/153 to 47/104/171.
- Overcast and snow exposures (ours, 2026-12-05, `post::{cloud_stops, SNOW_EXPOSURE, daylight}`, `cs_meter`): the
  meter exposes for the ground it sees, so an overcast forest drew white paint, road lines and the sky at the display's
  white, and snow drew grey. An overcast day (`Atmosphere::overcast`) is exposed 0.5 stop down in all (its rain's or
  snow's `WET_EXPOSURE` counted in), held where the sunny offset is less; a snow stage (`skylight::snowy`: the row
  names snow, or map 10 to 19) 1.58 stops up (snow's albedo over the land's, 0.6 over 0.2). Both fade out as the day's
  level halves in twilight; night is unchanged. Overcast forest 532 13:00, white Delta chase: mean 104 to 91, roof
  249-253 to 239-243, clipped 0.7 to 0.03 % (the same view under a clear sky: mean 78). Snow p95 of 255: Komarov 148
  to 201, Pian 118 to 183, Peklo cockpit 192 to 233. Rain p50: Sipirkakim 95 to 90, Luceram cockpit 72 to 68. DiRT's
  Vargasen has no snow row and stays as it was. Tried and dropped: holding the meter to the day's light on open ground
  (an incident-light meter): the metered share of it runs from 0.004 (Chevron's forest road) to 0.07 (open overcast
  ground) with no relation to the exposure a view wants (the canopy's shade is not in it), and fog reads as pale as
  snow (0.14 to 0.23).
- Sunlight scattered by cloud (2026-11-20, `skylight.wgsl` `sky_light_table`): the cover's overcast part of the sky's
  light is the clear sky's plus `CLOUD_SCATTER` (0.5) of the sun's on up-facing ground per share of cover past the
  clear sky's (`CLEAR_COVER` 0.12); before, it kept the clear sky's light, so broken cloud's shade was as dark as a clear
  sky's (Joux Verte grass lit over shade 5.9 in display values, CSP's road 1.4, the acrallycentral shot 1.3 to 1.7).
  Clear byte-identical; 13:00 start views, before and after (luma p5/p50/p95; RMSE of 255): 41_M partly 2/62/205 to
  3/68/197 (9.1), broken 2/62/205 to 4/72/194 (12.7); 54_E partly 4/52/122 to 5/58/131 (7.9), broken 4/52/121 to
  5/60/135 (10.2); 10_O 1.7, 2.6. Found alongside, not changed: against CSP the converted stages' remaining gap is
  global contrast (CSP's middle half of luma 71 to 86 at Sa Calobra 13:00, ours 44 to 75; the shot's p25/p75 0.54,
  ours 0.39), which three times the sky's light does not close (it lifts the whole frame through the exposure).
- Overcast haze and deck (2026-11-20, `skylight.wgsl` `cs_aerial`, `cloud_volume.wgsl` `volume_overcast_angle`): under
  an overcast sky the aerial table's haze is lit by the overcast sky's light averaged over the sphere (deck half
  `6 E / (7 pi)`, ground half albedo times `E / pi`, `E` = `OVERCAST_SHARE` of the clear light), as the sky view and the
  stage's light already were (`overcast_light`); before it kept the clear sky's sun and its forward Mie glow, about four
  times the overcast's light, so the haze over the deck and far terrain was pale and warm toward the hidden sun. The deck's
  light leaves its base as the CIE sky's, `3/7 (1 + 2 sin elevation)`. Joux Verte, heavy, view 25 degrees up: deck top
  rows 161 to 158, near the horizon 155 to 120 (brighter overhead now, as the CIE sky), mean colour 161/161/166 to
  134/137/143. Retail `--clouds heavy` 13:00 starts (luma p95): 21_O 221 to 185, 61_O 202 to 143, 54_O RMSE 3.4, 41_O
  and 10_O unchanged (no open sky).
  Once the sun is down the haze takes the clear sky's twilight (`scale.y`, not `scale.w`, which then holds the moon's
  direct light) fading out by `relight::NIGHT`: held, it lit an overcast night's haze to sky luma 140 over a black
  stage (the night row of `scripts/weather-sheet.py`); now 5 (before the change 15, the clear sky's twilight
  in-scatter); dusk unchanged (147 to 144).
- Crowns against CSP (2026-11-20, `shader.wgsl` `own_light`): a crown's sun through its leaves is `CROWN_TRANSMIT`
  (0.1, the leaf's neutral tint; was the tufts' 0.35, straw-tinted) and it keeps the sky's colour (was 0.4 of it).
  Measured on lossless AC + CSP captures at the Joux Verte shot and tree poses (`sol_01_clear`, `sol_06_overcast`,
  seasons off) with CSP's own sun from the probe (`ac.getSim().lightDirection`: 29.8 degrees up, compass 188.3 on the
  north-stated stage; the astronomical 9.7 / 226.9 used before is not what CSP draws at `SUN_ANGLE` 42.4): backlit
  spruces glowed lime and yellow where CSP's are olive. Pine blue over green 0.46 to 0.51 (CSP 0.67) and 0.56 to 0.60
  (0.71). Retail clear 13:00 and 17:30 starts (41_M, 10_O, 54_O, 21_O, 61_O): RMSE at most 1.4% (21_O 13:00, backlit
  firs a little darker and bluer). Found, not changed: CSP's frame has no black (luma p1 0.06, ours 0.008), so photo
  trees' black texels (opaque, in the textures) read lifted there and the pines' luma p90/p10 is 2.4 to 4.6 against
  ours 7 to 10; this is the global contrast gap above. On the backlit slopes CSP's grass over its road is 0.65, ours
  0.37 (overcast 0.69 and 0.60).
- Round crowns, no X-card seam (2026-11-20, `foliage.rs` `with_plants`, `shader.wgsl` `crown_radii`): a crown's
  ellipsoid is round across (one radius, the wider of x and z) and the shader estimates that radius from whichever
  screen derivative runs across, so crossed cards at any heading put a point at the same place in the crown; each wing
  had its own width before, and a light seam where two wings cross (Joux Verte's spruces split down the middle).
  Retail clear 13:00 and 17:30 starts: RMSE at most 1.3% (54_O 13:00). Tried, not kept: the normal and the sun's depth
  from the point of the ellipsoid the eye sees (one volume from any side) turned backlit spruces near black, CSP's are
  mid olive (the texels deep in a crown are what light it); a per-pixel, per-frame dithered alpha cut on crowns for TAA
  came out more ragged at the edges than the fixed cut.
- Cloud bases unlit by the ground (2026-11-20, `cloud_volume.wgsl` `volume_march`): a sunlit cloud's ambient is the
  sky's light from above only, diffused down by `1 / (1 + VOLUME_DIFFUSION depth to_sun.y)` (the light march's depth,
  `to_sun.y` at least 0.2). The former bounce (albedo 0.15 times the sun's and sky's light) lit a broken deck's bases
  nearly as bright as the sky between them: the clouds' light went to display values before the haze was added (linear now, 2026-12-18; the deck below measured then), so even a
  few percent of the sky's light lifts a dark base far (sky_above times 0 to 0.1 to 1: deck luma 108 to 191 to 214).
  Joux Verte, broken, 13:00, the deck 6 to 25 degrees up (luma p10/p50/p90): 199/204/213 to 161/188/210, the CSP shot
  149/177/197; partly's cumulus bases 156/178/209 to 92/167/209. Retail 13:00 start views show little sky: unchanged
  but 54_E partly p95 189 to 182.
  Partly's 0.35 is a weather-noise threshold input, not measured sky coverage; choosing a preset also changes the
  cloud field's seed and layer shape. Pengonpohja's approved view has cloud opacity above 0.5 on 97.5% of sampled
  visible sky pixels (raw transmittance diagnostic, top 500 rows, 2026-11-10), median opacity 1; all those pixels
  clip near white in the normal render. That is the view, not the preset: see the full-sky survey below.
  Full-sky cloud survey (2026-11-10, `cargo run --release -p rbr-render --example cloud_survey -- OUT [preset] [WIDTH]`):
  opacity > 0.5 over the whole upper hemisphere, equal solid angle, before exposure and terrain, 4 fields
  x 3 eyes x drift 0/900/1800 s. Clear 12-14% (FEW, 1-2 oktas), Partly 47-51% (SCT; NWS partly cloudy 3/8-5/8),
  Heavy 95-97% (OVC). Light at 0.5 gave 45-57%, no more than Partly; at 0.72 it gives 70-81% (BKN, 5-7 oktas), so
  `Clouds::Light` (now `Broken`) is 0.72. The `us_clouded` face keeps 0.5 (stage defaults unchanged). Light's shots against the RSF
  install: Luceram 0.56/255 RMS, Falstone 11.7/255 (less direct sun).
- Merge (2026-10-27): the four names are no longer accepted (`--enhance sky` is an unknown name); `LIGHTING` is the one
  pipeline override (was `SKY_LUT`, `CONTACT`, `PROBES`; `SUN_MASK` stays apart, it needs the pass). The 2D cloud layer
  is gone (`clouded`, `cloud_shape`, `cloud_face_lit`, `clouds.wgsl`): the cloud field's noise, `cloud_turn` and
  `cloud_shadow` live in `cloud_volume.wgsl`. `--enhance all` is byte-identical to before
  in 13 scenes. The sky in the baked reflection probes, wet roads, water and the car's paint no longer holds the 2D
  layer (up to 1/255 on a few thousand pixels, 3/255 at Valstagna's sea). `--no-relight` stays a debug state (the
  bake's light unrelit; the retail look's other users went 2026-12-03).

Albedo and shadow colour (2026-10-27, `lighting`; `examples/albedo_survey.rs`): terrain mean linear albedo (Y,
saturation): 41M/45O grass 0.12-0.13 (0.73), 61M dirt 0.18 (0.66), 10O snow 0.77, grey road/rock 0.33-0.36 (0.41 on
32M's limestone). Commonly quoted ranges (from memory; not checked): grass visible 0.08-0.15 (sat 0.6-0.7), dry soil
0.15-0.25, fresh snow 0.8-0.9, worn asphalt 0.05-0.2, concrete 0.3-0.5. So grass, dirt and snow are within range; only
neutral mid-bright surfaces run 2-3x high and grass is a little over-saturated. `albedo_remap` (`shader.wgsl`):
neutral surfaces with Y 0.2-0.6 lose up to 40% (snow over 0.7 untouched), saturation over 0.5 eased by up to 15%. Not on a
material with `ReRbrMeasured=1` (`mode.tint.w`), whose colours are measured already: it darkened Touquet's grey road dashes
(0.31 to 0.18) and not the brownish road under them.
Shadows are not a light fault (41M 15:30 tree shadow on grass: lit sat 0.71, shadow sat 0.56, cooler and greyer as
expected); the shadowed grass reads more saturated on screen because AgX desaturated the bright lit grass (the curve before
GT7), so the shared tone curve was left alone. Haze: `CLEAR_REACH` 15, 9, 4.5 to 7.7, 4.6, 2.3 km (crisp, plain, hazy) and
`DAY_HAZE` 18 to 33 km. 41M 2560x1440 scene 2.49 to 2.51 ms; additions off byte-identical on nine scenes.

Shadow lookups skip only taps that cannot change the pixel (2026-10-20: cockpit scene pass 13.9 to 11.5 ms at
2560x1440, frames equal). Tried and dropped: a min/max depth map of the cascades, corner taps first, a 1024 car map.

Cabin light: only the car's lit pipelines carry `CABIN`, and the open sky is a branch, not a `select` (2026-10-20:
cockpit scene pass 13.6 to 11.5 ms at 2560x1440, frames equal but 2 pixels by 1). Tried and dropped: an RG11B10
bloom chain. Shade about the car (2026-10-30, `cabin_shade`): the probes read a forest overhead about as bright as
the open sky (1.1 to 1.27 of it on 450, 523, 532) and their sun reach stays 1 under most trees, so the cabin kept its
light in shade. The first cascade at 5 x 5 points about the cabin now dims the window light to 0.7 where all is shade
(weighed by where each face looks out) and scales the sun bounced inside; per vertex (the sun map is visible to the
vertex stage), +0.05 ms at 4K (per pixel it was +0.6). Wythop 532 cockpit frames in shade darker, open and
overcast frames unchanged.
Window colour (2026-10-30, `cabin_window`): what lies outside the seen way is taken against the overhead per channel,
as `open_sky_light` against the mean; against the overhead's luma the sky's blue came in twice (in `day_sky` and in the
cube), and the Clio Rally3's white cage on Wythop 532 lit blue (blue minus red 78 to 33 of 255, the dash 40 to 18).
Day Gabiria Escort, night Sardian Clio, fog Alpes GC8 cockpits unchanged (20 pixels past 8 of 255).
Cabin lights once a frame (2026-12-17, `cabin_lights.rs`, `fs_cabin_lights`): the overhead and the light through the
windows are the same for every cabin pixel, so a 2x1 target takes them once per in-car view and the cabin reads them
(binding 25). Inside, `shade_car` takes `surroundings` only where it shows: lit paint on the outside, and on the interior
set only without the day's cabin light or for paint open to the sky past `CABIN_OUT.x` (below it the mix is the cabin's
own). 580 cockpit replay, frames byte-identical at 2, 8, 14 s: `scene: lit` Low 1080p 1.15 to 0.90 ms, Ultra 1440p 2.55
to 1.80 (GPU median 11.84 to 11.34); GPU at its lowest sclk with mclk 456 MHz (low-end proxy) Low 3.66 to 2.90 (median
14.70 to 14.08), Medium 3.89 to 3.14 (median 18.26 to 17.48). Taking these apart on that proxy (lit 4.13): the outside
lookups inside 1.3 ms, the window light 1.3, stage light, contact light and car shadow 0.1 to 0.3 each.
Cabin bounce (2026-12-19, `Context::create_pipeline`): set `CABIN` on both stages of lit draws. With only the
fragment override, `vertex` decoded cabin bounce as stage light and the fitted sun mean as a signed sky direction.
Lucéram 417M Golf at 6308, 14:30, 1600x900 against 863c8df90, a 12-tap local sun gather inside the vertex branch
was byte-identical with the override missing. Once enabled the gather changed the bottom 350 rows by 1.09/255
mean absolute channel value against the corrected bake alone, so leave it out. `cabin_irradiance` no longer
compresses the indirect daylight range (removed 2026-12-22 with the albedos lifted, light audit below).

Glare chain's first level (2026-12-17, user decision, `fs_glare_first`): a 4 x 4 box in 4 bilinear taps in place of the
13-tap filter, which the next levels keep. `post: bloom` 0.27 to 0.17 ms at 1080p, 0.44 to 0.26 at 1440p Ultra, 0.88 to
0.53 on the low-end proxy. A small bright light's glow at night is a little tighter (tail lights); day, golden, wet,
dusk and night frames 0.01-0.14% of pixels over 5% apart. The cheaper upsample too (4 taps for the tent) saved 0.06 ms
more and changed nothing more; not taken. Settings looked at the same day: a mirror resolution below 50% saves
nothing (a mirror pass costs its draws, not its pixels: 0.53 to 0.50 ms at 25% on the proxy), one mirror alone 0.2 ms;
no new setting (user: mirrors on or off is enough).
The car's probes once a frame (2026-12-17, `Probes::cells`, `frame.car_probes`): the cells about the car body, worked
out per car pixel (`probe_cells`), now on the CPU into the frame. Frames byte-identical (Low cockpit, Ultra cockpit and
chase); low-end proxy `scene: lit` Low cockpit 3.12 to 2.82 ms, Medium 3.40 to 3.07; Ultra 1440p cockpit 2.11 to 1.96.
Cockpit lighting (2026-12-17, user decision; launcher "Cockpit lighting", `viewer --cockpit-lighting`,
`CockpitLighting`): for everyone the contact light one texel (`cabin_contact`, was 3 x 3), the stage's shadow on the
cabin one cascade compare (`cabin_sun`, was `cabin_stage_lit`), no plastics' sheen (`cabin_sheen` gone); frames 0.1-0.3%
of pixels over 2% apart. Low (`CABIN_LOW`; the Low and Medium presets) also takes the car's shadow on the interior set in
one compare (`car_shadow_of`): harder, slightly stepped sun-patch edges, most with a low sun (0.07-0.09% of pixels over
10% apart). Proxy, Low cockpit, `scene: lit` (before the probes): 3.12 ms; the three for everyone about 0.45 less, Low
0.26 more (2.39 with all four, frame median 13.48 to 12.36).

Cabin bounce by the day's light (ours, 2026-10-30, `cabin_day_lit`): the constant inside floor and the sun's back share
are gone. A closed room's interreflection gives the bounce: E = (1 - sky) x rho / (1 - rho) x the mean light the
interior takes in, the sky's through the cabin's mean seen direction and the sun's mean n.l (`SunIn`). rho is the
area-weighted interior albedo (texel at each face's uv centroid at 64 px or less, times the vertex colour, per channel,
at most 0.9; the bounce per channel, so a tan cabin's is warm), over the faces that see the sky at most 0.6 to 0.9 of
the time (`cabin::OUTSIDE`): the interior set holds outside body panels, and the M3 E30's green livery (13.7 of its
28.7 m^2) lit its headliner teal (albedo 0.099 / 0.183 / 0.146, now 0.095 / 0.112 / 0.106; roof 19 / 44 / 34 of 255,
now 23 / 29 / 28). The light in (sky share, seen direction, the sun's n.l) is weighed so too (2026-10-31, with the
cabin's own exposure below): the body seen through the glass takes in light the cabin does not, and counted it made
the bounce 1.5 to 2.7 stops too bright (before, under one exposure, it took the M3's roof to 7 of 255 and was left
out). The day's window light and sky inside take `IBL_TINT` as the outside's ambient does (no visible change).
The wipers and needles are left out of the bake (2026-12-23, `MeshDamage::wiper`): parked, they left black blots on the
Alpine A110's dash top.
Measured (luma, the viewer's `cabin:` line) sky share (was) / albedo / bounce: Escort 0.090 (0.280) / 0.104 / 0.116,
GC8 0.068 (0.343) / 0.056 / 0.060, Clio Rally3 0.055 (0.361) / 0.084 / 0.092, 131 0.087 (0.222) / 0.152 / 0.179, 208
0.057 (0.296) / 0.087 / 0.095, Fiesta 0.059 (0.236) / 0.043 / 0.045, Yaris 0.059 (0.198) / 0.467 / 0.877, M3 E30 0.092
(0.380) / 0.108 / 0.122. Dark cabins fall off to the roof and
footwells, the white Yaris shell is lighter; the window term is untinted (`CABIN_DAY_RANGE` 0.03 to 4). The glass: the
sky's share through two clear faces, `(1 - F)^2` over the cosine-weighed hemisphere, 0.848 (`CABIN_SKY_THROUGH`; the
former 0.85 was this); the sun's from the blended panes facing it, weighed by area toward it, per measured direction
(`SunIn::through`; 208 at 19:30 about 0.8). Left heuristic: `CABIN_SHADE`, `CABIN_GAUGE_LEAST`.

Cabin bake (2026-12-24, `car::cabin::{bake, faces, points}`): the rays are traced at the car's opaque triangles (a tree
of boxes, `Faces`) from points 2 cm apart by position and normal (`Points`, each at the outermost of its vertices: of
two layers millimetres apart, the one seen), 24 a point and then 1.5 million more a car (`RAYS_AGAIN`), at most 1024 a
point, where the light is still uneven (a dark lining that sees a window by a few rays) and few points lie about it
(`Points::crowds`), and every baked term is laid evenly over 5 cm of the same surface
(`Points::spread`: by distance, off the plane and by the normal). A point with a face within 3 cm before it for three
rays in four takes no part in that (`Look::covered`; the Alpine's roof is lined twice) and sees what its largest face
does where that comes out (`largest_faces`, a panel's edge under a frame). The exterior's shell counts from 5 cm off a
face on (`Faces::seen_from`): the exterior models hold painted copies of what is seen through the glass (the Impreza
GC8's steering wheel, 2.9 cm over its horn button). Before, 64 rays a vertex stepped through a coarse grid of filled
cells: blotches of 0.6 to 0.67 EV on smooth linings (Alpine, Lancia, Golf, Saxo; the light's spread between vertices
within 10 cm) and 0.8 to 0.93 EV too dark, against 512 traced rays a vertex; with the new rays 0.14 to 0.15 EV and even
(all with the white albedos below). Over all 125 installed and built-in cars, the sky share at the faces' middles
against 256 traced rays: mean error 0.059 to 0.051, faces under a quarter of their light 10.1 to 2.9 % of the area, over
four times it 6.3 to 9.5 % (large faces with a corner in the open; seen in no picture of the worst six).
The rays by unevenness (2026-12-25, before by the crowd alone) take the roof linings' error against 40 times the rays
from 0.21 to 0.15 EV rms (Alpine), 0.50 to 0.41 (Saxo), 0.39 to 0.28 (Sierra), 0.41 to 0.32 (Lancia) and 0.33 to 0.26
(Golf), for 40 to 240 ms more a load. The load before that was no longer than the grid's (ms, old to new: Alpine 1387 to 861, Lancia 1605 to 858, Golf 1049 to 904, Saxo 1407 to 1045, Sierra 1569 to
1037, Clio Rally3 931 to 602, Escort 266 to 274; 50 and 90 more on the lightest, M3 E30 129 to 175, DiRT_ers 127 to
219).
The pale hard-edged patches on the linings are the sun through the windows (`--debug-view cabin-sun`) and stay.
`cabin_open` takes its cone's width from how far apart the open directions lie, not from their share: with side windows
and the roof between them open, the Saxo's instrument panel mirrored sky behind the roof. A finish that sees partly out
mirrors that softly, and a plastic or lacquer faintly (`finish_mirror`, `CABIN_MIRRORED`): sharp, a bright spot outside
stood hard-edged on the Saxo's instruments and in sparks along the Lancia's cage. Metals keep the open share whole.

The cubes hold no stars, the probes no moon either (2026-12-25, `frame.haze.y` 1 and 2, `starry`, `moon_shown`): a
cube's texel covers some 40 pixels of the view, a star filled one and stood in the paint and the glass as a white swirl.

The cabin's surroundings hold no sun (2026-12-25): the probes' sky is drawn without the sun's disc (`frame.haze.y`,
`sky`), and an interior finish mirrors them (`cabin_outside`), not the paint's cube. The disc at its real luminance
(30000) fell on one of the cube's texels or none; at the blurred levels the cabin reads it lit a face up to
`CABIN_DAY_RANGE`'s end, with a hard edge, where the sun itself (`cabin_sun`) does not reach: pale patches on the
Sierra's front cage bar (13 to 1 along it), its and the Saxo's metals burnt white.

The bake's albedos of BC7 textures (2026-12-24, `rgba_at_most` through `rbr_image::dds_level_rgba`): the decoder used
before reads DXT only, and what it could not read counted as white. All five built-in cars and most textures of the 17
DiRT Rally imports are BC7: their cabins were baked with albedo 0.9 throughout and no lifts, while the DXT cars had
their own. Now alike, linings stand 0.7 (Sierra's visor) to 2 EV (Golf's pillar, Lancia's roof) darker by day than
before, the DiRT 131's cage padding 1.6; their glass's tint is measured now too.

Cabin bounce per vertex, one exposure (user's call, 2026-11-25, `car::cabin::bounce`): each point's rays
(`Look::hits`) note the cabin face they meet on its front (a back hit, a door's outer skin from inside, gives
nothing: counted, it lit the DiRT Escort's cabin with the skins' outside light); three bounces of the faces' albedo
times their sky share, and of their sun as `c0 + c1 . d` over 64 directions past the car, give each vertex its sky
bounce (rgb, `bounce[1]`) and its sun bounce (`sky_dir`, `bounce[0]`, turned with the car), scaled to the measured mean
sun (`SunIn::bounce_scale`: the two bands smear the window-only sun over all directions). In place of the closed
room's bounce, `CABIN_WINDOW_LIGHT`, `CABIN_BOUNCE_SHARE` and the vertex near occlusion (`cabin_irradiance`; the
occlusion is left for `--debug-view` 2). The in-car view takes the outside's exposure (the cabin at 1/5 by night and 1/11 by day,
`IN_CAR_WEIGHT`): the cabin's own exposure, its taper and its composite pipeline are gone. Against DiRT screenshots
(Gabiria 15:00, lower third): Fiesta 38 against DiRT's 34, Escort RS 32 against 31 (were 53 and 43); one exposure
without the bounce crushed the Fiesta's dash (32, its detail gone). 14 cockpit scenes (day, golden, overcast, fog,
rain, snow, night; stock and DiRT cars), lower third: day 621 DiRT Fiesta 64 to 39, golden 532 Clio 54 to 41, fog Alpes
GC8 56 to 45, snow Peklo DiRT Escort 42 to 28, rain unchanged (the cabin metered no darker), nights within 2 levels.
Tried and dropped (user): the cabin lifted by 0.5 or 0.7 of its metered gap to the outside (Far Cry 5's GI-based local
exposure, McAuley 2018).

Gauge lights always on (user's call, 2026-11-25, `backlit`): every emissive mask lights its face at any hour at a
luminance of its own, added to the light the face reflects, so the exposure decides what shows (was by night and at dusk
only, the brighter of the two). A needle gauge's mask, a car texture's own and the start board's digits are a dial's
backlight, about 32 cd/m2 (`DIAL_LUMINANCE`, the former night value), drowned by day; a gauge pack config with no needle
(digits, bars, lamps; `Image::Dial::display`: 57 of the 100 RSF cars with packs, every DiRT display) a display's, 1000
cd/m2 by day (`DISPLAY_LUMINANCE`, a sunlight-readable dash), dimmed to a dial's along `frame.dusk.w` as a dash's light
sensor dims it. Day frames at 13:00 to golden hour: the DiRT Impreza's bar graph, dark under its hood, reads lit amber
(at 300 a dim amber); the 306's gear LED glows red, its LCD face warms a little; the i20 WRC 2020's and Clio Rally3's
screens a little brighter; the Escort's needle dials unchanged. Nights (Impreza, 306, i20, Clio, Escort) within 23 of
255 of before, where the reflected light now adds.

Cabin finishes (2026-11-25, `finish_mirror`, `finish.wgsl`): a converted car's interior material may carry DiRT Rally's own shading
constants (ours, `car_parts::finish`: `Finish` plain, flock or carbon, `FinishFresnel`, `FinishEnvironment`,
`FinishPhong`, `FinishNoise`, `FinishCarbon`, written by `rbr-dirt-rally`; `car::cabin::finish_uniform`, `mode.finish`).
They follow DiRT's DX11 interior shaders as disassembled (`share/data/shaderpack/dx11/shaderpack.pssg`, DXBC through
libvkd3d-shader, names from the RDEF chunk): `interior.fx` reflects `spec * lerp(FresnelMin, FresnelMax, min((1 -
n.v)^FresnelPower, 1)) * EnvironmentColour` of a cube (sharp or `_soft`) and adds the sun as `pow(sat(R.L), PhongPower)`
at that strength times `PhongScale`, `PhongColour`, the shadow and occlusion squared, its diffuse sun halved;
`interior_flock.fx` (suede) weighs both by a fuzz `(1 - (n.v)^0.8)^2 * noise(uv * NoiseSize) * (1 - sat(-n.y))` and
lerps the colour toward white by the fuzz times the sun's diffuse; `interior_carbon.fx` adds a Kajiya-Kay fibre highlight
along `TCarbonVectorMap` (red, blue) and a lacquer at `FresnelMin`. All three read `TOcclusionMap` on the second UVs. Ours:
the reflection is what the face sees of the outside through the windows (`cabin_open`) at the material's strength,
blended over the lit texel in linear light. Carbon keeps its authored blur. Plain and flock use the roughness and
gloss below. A soft reflection is still 70 % grey. The sun's Phong stays at `CABIN_PHONG` 2 (DiRT's diffuse sun is
halved). The fuzz is white at half the sun. The fibre direction comes from
the bump slot in the uv's screen-space frame (`carbon_fibre`, never used as a normal). Converted faces with a normal map
drop the game's -3 mip bias (`car::shading::draw_state`: 2048 to 4096 atlases and a weave repeated 300 to 500 times
alias at it). Faces without a finish (every RSF car) are unchanged. Frames (Escort, Impreza, 306; day, golden, night),
with the converter's occlusion now on its own layout: the Impreza's dash top lost its scrambled-AO pattern and reads a
plain grey with the sky's sheen (DiRT's `Matt`, Fresnel 0.2 to 1 at grazing); the Escort's Sparco spokes are satin (bare
metal 0.2 to 0.3), its painted cage and the carbon mirror the sky; the 306's dash and wheel are clean of blotches; by
night the 306's metal spoke mirrors the headlit fog (it was black).

Cockpit rear lamp spill (2026-12-19, `lamp_ground`): keep the rear patch at its physical value in the
cabin. Only the four road patches ahead need the 40× boost for indirect headlight visibility. Stage and body
lighting still take all five patches at their original weights. In the Golf on Luceram at 22:30, frame 6308,
the white left cage tube changed from RGB 51/26/37 to 2/1/5 in shadow (mean over x 375–417 and y 90–379
at 1600 × 900, 65°). Green instrument illumination remains visible.

Cockpit window light (2026-12-19, `cabin.wgsl`): the normal map now changes diffuse window light by the
difference between the mapped and mesh normals' cosines to the mean window direction. The bake supplies the
mesh cosine already. The stronger of screen contact and 52 % of the 30 cm near occlusion shades window light,
half as much on the bounce. This keeps shade under lips when the occluder is off screen. The contact and near
debug views still show each input separately. Analogue printing without a marked HUD circle picks up 10 % of
the skylight through its backlight mask. Using the brightest texels of the whole atlas instead flattened the
wheel stripe, horn and switch caps on the Golf. Night emission is unchanged.

Cabin materials (2026-12-19, `cabin_day_lit` and `finish_mirror`): plain and flock infer roughness from the Phong
exponent and vary the reflection mip with the gloss texel. The baked window direction and visible sky share shape
a broad highlight on satin surfaces and grazing sheen on fibres, even without an environment map. Smooth lacquer
gets a soft approximation of the binnacle reflected in the cover, in car space, attenuated over bright ink. The
Golf carries the dial curvature in the face normals because its print atlas has no matching normal map. Luceram
6308 at 08:30, 14:30 and 22:30, 65 degrees, checked against the previous Golf. The heater scales now keep
their dark backing under the green symbols. The Yaris cockpit also checked visually with the same replay inputs.

Exposure in the cockpit (until 2026-11-25, now one exposure, above; user's call, 2026-10-31; was one exposure, the cabin metered at 1/2 of the outside, before that
2/5): the outside and the cabin (nearer than `post::CABIN_REACH`) are metered apart (`cs_meter`, 128 bins each), as the
eye adapts to the dash when it looks there. The outside's meter counts the cabin at 1/5 (`IN_CAR_WEIGHT`): at 1/2 the
dark cabin held the outside 1.5 to 2 stops over (Escort road 168 of 255; metered alone 91). The cabin takes its own
exposure, eased as the outside's, at least the outside's and at most 4 stops over it (`CABIN_STOPS`), its darkest
values lifted by a toe (`CABIN_TOE`, 1 stop at black, a sixty-fifth at middle grey; both changed 2026-11-01, below), in a composite pipeline of its
own (`CABIN`). The glow and the light shafts keep the outside's exposure (at the cabin's they lit the pillars with a
green haze); a pixel takes the cabin's only when its 3 x 3 are all cabin (a softer blend drew a dark band inside the
pillars, or a bright halo outside them). Chosen against more cabin light (the light is right, above), a shadow-side
local exposure and the curve's toe alone, then from cabin weights 0, 1/5, 1/2 by 3, 4, 5 stops. Eight day cockpit
shots, means: outside 149 to 125, cabin 35 to 62, pixels at 8 or below 24.9 to 14.0 %, cabin detail (mean |luma - its
5 px blur|) 4.3 to 7.5; the two nights within a few levels. Post pass 0.29 to 0.36 ms (Escort cockpit, 1080p); the 24
outside shots byte-identical; 4 s of driving (Escort, Clio) hold the cabin within 2 levels, no pumping. Left: glass
that writes depth (the Clio Rally3's `CarPlastic` side windows) and the rear-view mirror count as cabin, so what is
seen in them takes the cabin's exposure (about 1.5 stops over on the Clio); the forest shots' door cards stay dark (5
to 7 stops under the road, which their light is).

The cabin's lift tapered (2026-11-13, `CABIN_TAPER`, user's pick of 0.25, 0.1 and the lift off): the lift took the sun
on cabin faces, the outside's own light, 2.5 stops over the outside (no reference shot had the sun in the cabin), so
the 911 GT3 RS 2007's door card burnt white from black texels (244 of 255; 138 at the outside's exposure, the plain
diffuse class, `Kf` 0). The lift is now `x + (g - 1) k x / (k + x)` of the outside's exposure, `k` 0.1 of `KEY`, `x`
the darker of the pixel and the glare chain's luminance about it, so the dials' white figures keep their dark face's
lift. That frame at 13:00: door top 197 to 123, sunlit dash 141 to 86, headliner 26 to 22 (lift off: 101, 52, 4).
Ten cockpit reference shots: days 6.5 to 9.5 % RMSE (bright cabin faces down, the GC8's white dash most), nights 0.02
to 2.2 %; the outside's exposure and outside views unchanged. Tried: the lift at 1.5 stops (the shade darker as much,
headliner 13, the door card 228), the taper by the pixel alone (the dials' figures lost a stop), `k` 0.25 (days 4.2
to 6.9 %), the lift off (days 11 to 16 %, the dials near unreadable).

Cabin depth (user's pick of five looks, 2026-11-01, `cabin_day_lit`): the sky share came out near zero on most faces,
so the bounce, the same on every face, lit nearly all of the cabin and it read flat. Three causes, three changes. The
bake took the exterior set's own low-detail cabin (Escort Mk II `e_internal`, i20 WRC 2020 `e_tablero`, `e_jaula`;
never drawn in the in-car view) as solid over the interior's dash: now only the exterior's painted shell
(`car::cabin::shell`, `Kf` over 0) casts with the interior set (mean sky share Escort 0.070 to 0.076, i20 0.090 to
0.104). The window light counts twice and the bounce half (`CABIN_WINDOW_LIGHT`, `CABIN_BOUNCE_SHARE`). What the
cabin's own faces close off nearby takes window light and half as much bounce (`CABIN_NEAR_BOUNCE`; in full it took
the Fiat 131's tan dash under its hood to black): per vertex, the rays that meet a face within 0.3 m
(`car::cabin::NEAR`, in `Vertex::occlusion`), and per pixel the cabin's contact shading at 0.2 m and strength 2.5 over the
cabin's depth, which the in-car view now lays in the prepass (`pipelines::prepassed`), read over 3 x 3 half-size texels
(one texel left a fixed speckle). The cabin's exposure is held to 2.5 stops over the outside's and the toe is gone (the
look keeps its blacks; alone the change was barely visible), dial faces at least half the open sky's light
(`CABIN_GAUGE_LEAST`, was a quarter). All 10 cockpit shots change (RMSE 1.7 % nights to 11.6 % fog Alpes GC8): dash tops
under the glass lit, binnacles, footwells and cage roofs dark, the GC8's blue cage no longer glowing. 1080p cockpit
scene pass (RX 9060 XT) 3.35 to 2.98 ms on 621 i20, 2.67 to 2.64 on Alpes GC8: the cabin's depth hides the stage
behind the dash. Tried and dropped: the near occlusion at twice its weight on the bounce too (recessed dash faces
black), the original textures in place of the upscaler's (grainier, no less flat).

Cockpit clear coat (2026-11-25, `cockpit_coat` in `shader.wgsl`): by day the paint seen from the cockpit (the body
outside the interior set, and in it paint open to the sky by `CABIN_OUT`) takes the outside view's clear coat (Schlick,
`environment_reflectance` at `COAT_ROUGHNESS`, `COAT_STRENGTH`, `paint_mirrored`) in place of the game's reflection; all
cars. Without `cabin_open`: its cone about the sky the bonnet sees left out the bonnet's grazing reflection toward the
horizon ahead, so the bonnet read flat (debug view: open share 1, cone 0 over most of the DiRT Impreza's bonnet). Not in
the cockpit: rain on the paint (`wet_paint`), the body's occlusion. Night unchanged.

Surroundings cube in the cockpit (2026-11-25, `update_reflection`): at `--detail ultra` (the launcher's "Sharper shadows
and reflections") by day the car-centred cube is drawn in the cockpit too (as outside at ultra: 256 texels, a face a
frame; not measured in the cockpit), so the bonnet's coat and the cabin's finishes mirror what the outside view's paint
does; at high the probes. Not `--reflections`: the launcher offers it as the wet roads' setting.
The 306 Maxi's black bonnet light rig (paint) at 621 by day reads glossy, mirroring the sky ahead; with the probes it
mirrored the blurred trees.

Exterior finishes (2026-11-25, `finish.wgsl`, shared with the cabin's): DiRT's exterior pixel shaders as disassembled
(`car_basic.cg.fp_*`): paint, Shiny Metal (`carpaint_metallic.fx`), wheel and lights pod lerp the lit colour toward the
untinted cube by `lerp(FresnelValues.y, .z, f) * sat(2 * spec)`, `f` a steep sigmoid in n.v whose packing of the fx's
min, max and power is not read (ours: the interior's power curve on the min and max); a metallic flake toward the sun's
colour by `pow(R.L, 10)` where the specular is past 0.5; the pod's reflection times `sat(1.8 * lit colour)` (linear);
`car_matt.fx` a Phong highlight alone (`SpecularHighlightPower`, `...Strength`); discs, grills and suspension neither,
and `EnvironmentColour` is read by none. The converter's kinds `exterior` and `gated` (`FinishSpecular` the gain on the
texel, 2 times the reference it was written with) take the reflection in the outside view's light in place of the
class's and of the clear coat, the sun's lobe at `EXTERIOR_PHONG` 0.2 (not calibrated); the paint keeps the clear coat.
The interior's kinds stay in the cabin's light only: the outside's copy of the cabin (`e_internal`) has no cabin bake,
and with the exterior path its pillars mirrored the sky. An RSF car's rim (`CarRim`, no finish of its own) takes DiRT's
wheel (`car::shading::class_finish`: Fresnel 0.1 to 0.5, flake power 10, gain 2) with its specular from the texel's
brightness over `WHEEL_LUMA`, `WHEEL_SPECULAR` 0.1 to 0.55 (DiRT's wheel maps: 0 to 0.25 dark, 0.5 to 0.6 bright on the
Impreza, Escort, 306), in place of `RIM_METAL`'s grey mirror (0.55 at any angle), which the tyre's wall keeps. Seen: the
Escort Cosworth's white rims a little less white face on, sharper; the GDA Impreza's gold spokes a sheen; i20 and Evo IX
barely change (dark rims). The other classes take no finish: they say too little of what a part is made of. Seen: the Impreza's gold wheels mirror the sky in the spokes,
the lamp pods stay dark; trim changes are small, as DiRT's own constants make them.

Interior sheen (2026-10-31, `cabin_sheen`): every cabin face but paint open to the sky (the bonnet through the glass,
`CABIN_OUT`) reflects as a low-gloss plastic, `environment_reflectance` at roughness 0.8 (2 to 3 %) of the cube's
level 3, where the reflected ray leaves the car (`cabin_open`). A class with a Fresnel kept the paint's reflection: the
Clio Rally3's dash is `CarPaintInt` with `Kf` 1 from `FresnelMin` 0 (9 installed cars; 70 have 0.21 / 0.44) and read
as glass; the rest took a smooth F0 0.04, a third of the sky at a grazing angle. Mlynky 135 Clio cockpit 19:30: dash
top 108 to 85 of 255 (no sheen 86). Cockpit reference shots 1 to 2.6 % RMSE by day (Fiesta's grey dash 6.5 %), nights
0.02 to 0.04 %, outside shots byte-identical. The dash still reads blue-grey: near-black texels under the cabin's own
exposure and the sky through the windscreen.

Cabin albedo and colour (ours, 2026-11-12, `cabin_day_lit`; picked by the user 2026-11-12): the cabin textures' darks
decode at 2.2 to an albedo of 0.003 to 0.02, so dark dashes, wheels and door cards had no form and the cabin's
exposure burnt the labels out. Now gamma 1.6 for them (`CABIN_GAMMA`; the dials keep 2.2), a soft floor of 0.012
where a face's reflection stays in the car (`CABIN_INWARD`), and 0.7 of the window's and bounce light's colour taken
out, the sheen's too (`CABIN_NEUTRAL`; the sun keeps its own): the Fiesta Rally2's dash at Luceram 08:30 53 / 67 / 91
to 102 / 108 / 120 of 255. Ten cockpit shots at 2560x1440: days 5.6 to 13.1 % RMSE (i20 WRC most), the nights 0.16 %
(the sheen's colour), outside shots byte-identical; the brighter cabin takes the road a little darker (the outside's
meter counts the cabin at 1/5). The bounce's mean albedo (`frame.cabin`) is still taken at 2.2. Tried and dropped: a
normal from the texel's brightness (nothing at slope 3, wet blotches at 8), a procedural grain bump (not seen under
TAA), the sheen at roughness 0.55 (reads wet), a glass reflection over the dials (a grey veil), the bounce at 0.75 to
1 (slight), the floor alone at 0.02 or as a rough dielectric's share of the light (the i20's flocked dash a flat grey,
its texture gone), a floor in proportion to the texel (the cabin's exposure takes it back), the upscaler off (grainier,
as harsh). Per-car art (branch `render/car-look-sidecar`: a material sidecar, remodelled parts, a repainted Fiat 131
texture) gave less than this for one car each.

Cockpit debug view (viewer `--debug-view cabin-sky|cabin-near|cabin-contact|cabin-light|cabin-albedo|cabin-sun`, ours;
`renderer::DebugView`): the interior set draws one term of its light (`cabin_debug`: the sky share, the near openness,
the contact shading, the irradiance over the open sky's, half of it mid-grey, the albedo, the sun's patches) as a
display grey, past the exposure and the tone curve in
`post.wgsl` (`DEBUG_VIEW`), every other pixel as normal; the frame without it byte-identical.

The car's sun shadow (2026-10-30, `car_shadow`): a penumbra by the sun's disc and the casters' mean distance (3x3
search, PCSS as the cascades), taps a texel apart, at most 9 a side and the range's reach. The fixed 4x4 taps 4 cm
apart over 3 mm texels drew a 1 cm grid of steps where the sun came through the glass (208 binnacle, 19:30). 580 208
chase RMSE under 1 %; cost not measured.
On the cabin's faces it counts casters from 1 mm off, not 12 (2026-12-25, `CAR_SHADOW_BIAS`): each tap compares with
the face's plane there. From 60 to 84 degrees from the sun that fades back to the 12 mm: following a steeper face's
plane let new light onto the i20's roof edge. Before, the sun and the moon lit what lies within 12 mm of the shell: a
line above the Alpine's windscreen (418 to 93 cd/m2), streaks on the Sierra's lining. Paint, glass and ground keep the
12 mm. On the paint each tap follows the smooth normal's plane too (2026-12-25), with a wider margin where the drawn
triangle's own plane leaves it (`flat_normal`; at most 80 mm, `CAR_SHADOW_APART`): without it a door the sun grazes showed
stripes a texel wide (Golf, 4K). The triangle's plane alone showed the triangles; a wider margin cut the bumper's shadow.
With the rest of 2026-12-25 +0.03 ms of scene pass (Golf cockpit, 1080p: dry, rain and night).

The headlights' bounce on faces turned down (2026-12-25, `cabin_irradiance`): only what they see of the lit road
(`cabin_open` toward it). In full, as if no floor or dash lay under them, it showed the Alpine's headlining pale at
night (0.025 to 0.001 cd/m2; the moon was not it: `cabin-sun` 0 there).

Night cabin (ours, 2026-11-19, `CABIN_LAMP_LIGHT`): the headlights' bounce in the lit cabin (`cabin_irradiance`) is 40 times its physical value, since the physical one left the dash, wheel and doors black (the road's 1 to 5 lux through the glass on albedo 0.05 is about 0.002 cd/m2). 8 times showed outlines only. Night Luceram 131 and Sardian Clio cockpits: the dash, wheel, door card and headliner read as dark shapes; the windscreen's mean brightness 82.0 to 80.6 and 111.2 to 109.1 (the cabin counts at 1/5 in the outside's meter), clipped 3.8 to 3.5 % and 7.0 to 6.8 %; Gabiria day cockpit byte-identical. Not checked: dusk, main beam, light dashes. Raising `CABIN_BOUNCE` (the lighting-off path's) changes nothing here.

Night local exposure (ours, 2026-11-19, `LOCAL_NIGHT` in `post.wgsl`): with the adapting light under EV100 6 the local exposure starts at 1 stop and takes 0.9 of the excess (the day's 2 and 0.8), fading to those by EV100 10. At the day's values the lit lamps' beam was a white wall over the road in the lit night cockpit (windscreen clipped 3.5 % Luceram, 6.8 % Sardian; 0.3 and 2.5 % after; rain mist and particles are not the cause: without them it was whiter). The same values everywhere dimmed the golden hour's sky and glow (RMSE 8 to 10 % on golden 580, 621 and day 621), hence the gate. Seven reference shots against before: the night chases (Gabiria Fiesta 6.7 %, Sardian M3 2.4 %) change, three days and golden hours byte-identical, golden 532 0.7 % and day 621 0.05 % (inside the fade).

In-car local exposure by day (ours, 2026-11-27, user: a dark band on the road above the Fiat 131's bonnet, `CAR_SUN`, `CAR_REACH` in `post.wgsl`/`post.rs`): the white bonnet's glare, in the broad light the local exposure reads, took up to a stop off the view above it (road 104 to 85 of 255 over 100 px; flat with the local exposure off). In the in-car view the glare chain's first level (`glare_tap`) leaves out pixels nearer than 3.5 m (the car's: `Meter::fixed.y`) from the broad light, fading in as the sun's height goes 0.1 to 0.3: the road is flat. Night and golden cockpit shots byte-identical; the day, rain and snow ones up to 36 levels brighter in the view out. Tried: the night values off by day and the start a stop later (road 104 to 96); leaving out only what lies past the cabin's 2 m (the bonnet is within it, no change); leaving the car out at night too (the night shots up to 130 levels off).
Since 2026-11-29 (user: the cabin "so white, so bright vs the outside" at a low sun, M3 E36 and Fiesta Rally3, Chevron 7.7 h, sun 25 degrees) only the car between the cabin's 2 m and 3.5 m is left out: left out too, the cabin's sunlit dash, seats and cage took no local exposure while the outside's highlights did, and went white. User-tested on the M3: better. The Fiat 131's bonnet lies within the 2 m (see the try above); re-checked 2026-12-05 with the pixel's own light (below): no band.

Local exposure's start by day and the pixel's own light (ours, 2026-12-05, user: "a lot of black hue around stuff", a white car under an overcast sky, Chevron's white lines; `LOCAL_FROM`, `LOCAL_OWN` in `post.wgsl`): the broad light is a blur and knows no edges, so the dark beside a bright thing was exposed down with it (a white Delta's glass and trim 0.4 to 0.5 stops, the asphalt along a white line, the trees before an overcast sky), and starting 2 stops over `KEY` it greyed white surfaces themselves (the Delta's roof 249 to 231 of 255, an overcast sky 221 to 202-218). The broad light now counts at a pixel no more than 1 stop over the pixel's own light, and by day the start is 2.5 stops (the night's values as they were; 3 clipped the view out of a cabin, 621 overcast cockpit 0.1, 0.7, 2.9 % at 2, 2.5, 3, and sunlit snow). On the Delta shot the dark and mid pixels the old rule reached read as with the local exposure off (63 and 127 of 255; the old rule 61 and 122). The 47 reference shots against before: 4 byte-identical, 10 under 1 % RMSE, 20 from 1 to 3 % (sunny and golden: mid-tones as they were, skies and highlights 6 to 14 levels brighter), 8 from 3 to 6 % (overcast and rain), the 5 snow shots 14 to 20 %. More clips at a low sun and from a cabin: golden 621 fly-by 2.0 to 4.1 % of the frame, 621 overcast cockpit 0.2 to 0.7 %, Hafren 2 cockpit 0.7 to 1.5 %. Night Gabiria chase 2.7 % RMSE: the car's rear about its tail lamps is no longer exposed down with them. The Fiat 131's bonnet (open above): Luceram 12:30 cockpit shows no dark band, and with `CAR_SUN`'s cut off the picture is byte-identical, so the cut may no longer be needed (not removed).
A stage drawn without a car is an outside view (`Renderer::outside_view` starts true, 2026-12-05): started false, a carless camera took the in-car meter weights and the 2 to 3.5 m cut of the broad light, a seam across a white line 3.5 m ahead (Chevron's lab shots).
Tone curve: Natural Mod Filter 42.1's in place of GT7's (user's pick from the shots, 2026-11-21; its Pure tone map, used as is, `notes/references`; `post.wgsl` `tone_curve`): Uchimura's curve per channel in linear Rec.709 (m 0.1, l 0.3, contrast and black 1, so `x` to the shoulder then an exponential to the peak), then a vibrance in display light (+0.25 below saturation 0.35, scaled by 1 - saturation; -0.2 of the excess above). The exposed light is scaled by `TONE_SCALE` 0.3905 so `KEY` still shows at 0.415 of white; HDR peaks the curve at the headroom. GT7's `whitened` went with it: a lamp past white now stays red (Sardian M3 tails, white cores before). The 37 reference shots against GT7 from the same build: saturation down 15% on average (-32% to +22%; sunny and golden scenes most, snow and fog least), RMSE 2.0-4.5% (Calobra 7.9% and Joux Verte 7.2% include main's foliage change); `GLARE_WHITE` kept at GT7's white. HDR not looked at on a display.
Tuned against photographs (user's pick 2026-12-15, "fit" of three; "Colour chart" below): Uchimura's full curve
(`TONE_A` contrast 1.1, `TONE_C` black 1.2, `TONE_L` 0.15), `TONE_SCALE` 0.5522 (half a stop up): `KEY` shows at 0.50
of white, the shoulder from 0.22 (was 0.37).

The stage's shadow in the cabin (2026-11-11, `cabin_stage_lit`): a box of the first cascade's texels `CABIN_PENUMBRA`
(6 cm) to each side, 1 to 4 texels by the map's detail, in `texel_filter`'s taps for any width (k + 1 bilinear taps a
side for 2k + 1 texels, no gaps). The one filtered compare of before drew a tree's shadow on the dash and the door as
stair-stepped blocks (Pirttikulma 15:00, quattro door, Fiesta dash); `soft_filter`'s search with taps 2 texels apart
(2026-11-10) left a dot grid that the sheen below showed. Scene pass, Fiesta cockpit there at 1080p ultra: 2.70 ms
before and 2.69 after.

The sun's sheen in the cabin (2026-11-11, `CABIN_HIGHLIGHT`): the cabin's faces in the sun take a rough plastic's
highlight (`sun_lobe`, m 0.5), at most 0.035 (uncapped, the lobe's grazing Fresnel lit the dash white, which had the
highlight left out; at 0.2 and 0.08 the patches still clipped under the cabin's exposure). Without it a dark cabin's
sun did not show: the Fiesta's dash (albedo 0.04) moved 41 to 52 of 255 between shade and sun while its irradiance
moved 2.3x, and neither `CABIN_SHADE` 0.35 nor a fixed cabin exposure changed that visibly. Not on the dial faces.
The eight cockpit reference shots rendered (Gabiria 131, 621 i20, Luceram Fiesta, Alpes GC8, 532 Clio, Pirttikulma
quattro, Peklo GC8, Sardian Clio) are byte-identical: none has the sun on a cabin face.
At most 0.006 since 2026-12-25, and of a face's albedo `a` the sun gets back `a * a / (a + 0.04)` (`cabin_matt`): the
lifted albedos hold the surface's 4 %, which mirrors the sun one way (the finish's lobe, the sheen) and is not matt.
A black (0.04) square to a sun 26 degrees up behind glass gives 0.35 of a real road's (0.17) light: 350 to 450 cd/m2
beside the Playground's sunny road (1000 to 1300, an albedo of only 0.065 to 0.1). Dash ends in the sun there, cd/m2
(shown of 255) before and after: Golf (0.054) 1463 (191) to 800 (152), Saxo (0.036) 827 (150) to 415 (106), Sierra
402 (78) to 179 (51), Lancia (0.018) 391 (83) to 140 (45); the Alpine's door top 568 (105) to 343 (79). Whites in the
sun lose 5 to 9 % (0 to 10 of 255), a colour of 0.2 up to 17 %, the finishes' lobes and the dials nothing.

## Mirrors

Ours: `mirrors/` (detection, views), `renderer/mirrors.rs` (passes), `mirrors.wgsl`; `viewer --mirrors on|off`,
launcher "Mirrors" (default on). Off: no passes, the frame byte-identical (6 views, 2026-10-19). How often and how sharp is the
Reflections group's (2026-11-25): `--reflection-rate 1|2|3` draws each mirror every that many frames, taking turns
(`mirrors::Rate::due`), and `--reflection-res 50|75|100` scales an image's size by the share before the rounding to `STEP` and the
cap at `MOST` (`mirrors::view`; 100 % is the size before). Without them, `--detail` sets the pair (high 3 and 50, ultra 1 and 100);
`--mirrors 1|2|3` still means on, and sets the rate when `--reflection-rate` is absent.

- Found at load from the cockpit eye (`Mounts`, `mirrors/mod.rs`): the `*mirrorglass*` parts (else the `*mirror*`
  housings' faces) and the opaque glass-class faces (retail cars), in panes of welded, coplanar faces. A pane is a
  mirror when the eye's line reflects back along the car, it is 3-45 cm, 0.2-1.5 m ahead, at most 45 cm below the
  eye, flat to 10 % of its size, its faces fill 55 % of their box, and the eye sees it past opaque non-glass faces;
  the largest by its faces' area, one per side and one centre. No named centre mirror (community cars): the largest
  opaque pane hanging there. Not flat: the cube as before.
- Set for the driver (2026-11-13, `Glass::aim`, user's call: the mirrors of the M3 E36 and the 911 GT3 RS 2007 and 2010
  showed only the car): the image is reflected across the plane through the glass's centre that sends the cockpit
  eye's line back along the car, not across the glass as modelled. A door mirror's line goes outward by 0.75 of the
  glass's half width as the eye sees it and down by 0.3 of its half height (the flank at the inner edge, the horizon
  above the middle); the centre one straight back, 2 degrees down but at most half its half height (the horizon was
  off the A110's 5 cm glass, which spans 1.5 degrees either way). Set at load and again when the seat is nudged
  (`camera_prefs::Session::apply`). The glass samples the image where it lies on screen (the view before the
  reflection), and the image starts 3 cm plus the glass's reach before the plane (its housing left out).
  As modelled (99 added packs, 50 RSF and retail, 235 door mirrors): 52 showed only the car, 98 looked over 15 degrees
  outward, lines from 45 degrees inward to 57 outward and 51 down to 14 up; set, all 1 to 5 degrees outward, median
  9 % of the glass the car's own, one over 60 % (Celica ST185, right).
- Ranked by box area the rim about the glass won over it on the 911 GT3 RS 2010 (54 cm2 in a 23 x 16 cm box against
  the glass's 275; the glass kept the cube), and the M3 E36's and 911 GT3 RS 2007's mirrors were a larger pane than
  their glass. At 4 % the Peugeot 208 R2's centre glass (9 mm off over 22 cm) lost to its rim and the Fiesta Rally3,
  Rally4 and R2 2019 had no centre mirror; the 911 GT3 RS 2007's centre mirror was a lone triangle and the Yaris WRC
  2018's four faces 39 cm wide turned 45 degrees (both dropped). 303 mirrors over the 149, 301 before; 10 cars with
  none, as before.
- Survey (`examples/mirror_survey.rs`, also by a model's `.sgc` path): the retail cars 2 door mirrors each, Lancer Evo
  VII 1 door + centre, Impreza 2000 2 + centre; each with where its line goes and the car's share of its glass.
- View: `crop * VP * R`, R the reflection across the glass, crop the glass's screen box with x flipped, z row for an
  oblique near plane 1 cm past the glass. Image about 1:1 with the glass, 32 px steps, at most 1024 x 512. Rates take
  turns between mirrors.
- Under TAA each image is drawn with its own sub-texel jitter (Halton by the layer's draws), which the glass samples it
  by, so the main view's resolve gathers its edges (2026-10-31, no cost). The windscreen's curve shears its image low on
  the pane: an edge along a texel row showed as fins about 10 texels long, halved by a 2048 image (tried for Ultra,
  +1 ms) and only softened by a blur or FXAA; the jitter with TAA's glass-over-the-car rule removes them at 1024.
- Mirrors (2026-12-19, `Renderer::draw_mirrors`) draw the stage to 300 m, sky, analytic fog, car, ghosts and lamps
  with the frame's sun cascades and exposure. They discard depth after the scene and skip precipitation, dust,
  spray and other particles. Only the glass's pipelines have `MIRRORS`. Enabling it in the shared shader cost
  1.1 ms a frame at 1440p (M-series).
  Two 45-frame profiles per build at 1080p (45O Impreza 2000 cockpit, heavy rain, light fog, two mirrors every
  frame, Cargo test profile) measured 0.47–0.48 ms for mirrors with particles and 0.38–0.41 ms without.
- Cost over Off, Evo X R4 cockpit, min of 5 (2026-10-19): every frame +0.66-0.82 ms at 1080p, +0.71-0.75 at 1440p,
  +0.71-1.13 at 4K; every 2nd +0.29-0.45; every 3rd +0.18-0.34.
- `--profile` times each layer (`mirror 1` to `4`; `windscreen reflection` until 2026-12-03). RX 9060 XT, 1080p ultra cockpits
  (2026-10-31): the windscreen's 1.2-1.5 ms every frame, the mirrors' 0.4-1.0 each; the stage in the windscreen's
  only 0.3 (the cabin hides it, a reach of 10 m costs as 300), the rain in it 0.07. Since drawn every 2nd frame (user's
  call, 2026-10-31): 532 Clio cockpit GPU frame 12.02 to 11.08 ms, mirrors 2.01 to 1.34.
- At 4K (2026-11-06, visual trade, for everyone): images at most as dense as on a 1440-pixel-high screen
  (`mirrors::DENSEST`; door mirrors were 416x416 and 800x288 at 1:1, the windscreen's 1024x352 stays at `MOST`).
  Median of 3, 4K: mirrors 127 cockpit 1.68 to 1.21 ms, 450 rain cockpit 0.96 to 0.84. 1080p and 1440p unchanged; 4K
  cockpit shots RMSE 0.001-0.004, the mirror slightly softer. Tried and dropped: a one-tap sun shadow in the passes (no
  gain), reach 150 m (no gain), the windscreen's image at a quarter (-0.18 ms of its 1.0 in rain), the grass thinning
  and ending at 55 m (-0.04 ms, less grass).
- The passes draw the lit opaque draws (the cabin, the flank) first, as the main view does (2026-11-06): the stage
  behind them fails the depth test. The windscreen's pass was the stage 0.57 ms, the car 0.3 (450 rain, 4K); now 0.99
  to 0.60 ms, 127 cockpit 0.44 to 0.35; 4K cockpit shots byte-identical.

### Cost on an M3 Pro (2026-10-29)

GPU frame time, `viewer --screenshot --frames 60` mid-drive (`render-shots.py`'s placement), 1080p, M3 Pro 14-core
GPU; each choice off from the launcher's High. Seven shots: 580 day chase, 52 gravel, 450 cockpit, 417 heavy rain
chase and cockpit, 126 night, 413 snow. Repeats within 0.5 %.

| Choice | Cost |
| --- | --- |
| `lighting` | 3.6-13.9 ms (18-53 %; 580 day most); load +1.1 to 6.2 s (occlusion, bounce, probes) |
| `particles` | 4.7-6.2 ms heavy rain (rain pass ~4.8, more in the mirrors), 1.5 snow, 0.2 dry |
| `wet` | 3.1-5.6 ms in rain, 0 dry; `--reflections` high to off 2.5-3.5 rain, 1.2 dry 580 (water); medium 1.0-1.6, low 1.6-2.2 |
| `--detail ultra` | +3.6-6.1 ms (+14-38 %; cascades 6.1 to 11.8 ms on 450) |
| `grass` | +3.5-4.2 ms; most in the cascades (+2.3) and the surroundings cube (+0.8), waiting profile |
| `--mirrors 1` | 0.1-0.3 ms dry cockpit, 2.9 heavy rain (the rain drawn in them ~2.2); every 2nd/3rd by the rate |
| `cabin` | 1.0-1.4 ms in the cockpit |
| contact shadow (always) | 0.1-0.8 ms |
| `--anti-aliasing off` | -0.5 to -0.75 ms |
| `anisotropy`, `decals`, `water`, tyre marks | within noise |

Presets 1080p (native 3024x1964 on 580, 450, 417 x2): Low 5.7-8.8 ms (8.0-13.3), Medium 7.2-13.6 (13.1-32.1, measured
with low reflections), High 11.4-26.2 (23.7-47.6), Ultra 15.9-33.9 (33.1-63.7). Native at render scale 67 %: 15.9-27.5.
Lighting on with the rest cut saves only 1.5-2 ms dry. Tried: sun maps at 1024 saved 0.4-1.9 ms (the cascades are
geometry-bound), so no cheaper lighting tier by size.

Presets at 4K (2026-11-22, cachy's RX 9060 XT; GPU frame: the profile's passes, the shadow thread once; `--frames
60 --profile`, the launcher's arguments of each): 580 chase, 621 cockpit, Gabiria fly-by dry, Luceram cockpit and
Sipirkakim chase in heavy rain. Low 11.3, 7.7, 6.5, 9.0, 6.4 ms; Medium with lighting, no grass, wet roads medium 14.2,
11.6, 11.3, 14.9, 9.8; with light grass and wet roads low (the preset since) 14.1, 11.9, 11.5, 14.4, 8.9; High 14.7,
13.9, 11.9, 17.5, 10.7; High with dense grass 15.5, 15.2, 12.7, 17.8, 10.7 (not taken: up to 1.3 ms, the mirrors draw
it too); Ultra 17.0, 16.6, 13.9, 19.6, 12.2. Light grass costs Medium 0.2-0.3 ms, the scenery's reflections it drops
0.5-0.9 in rain.

Low preset (2026-12-03, user decision: Low becomes a cheaper version of our look; the retail look, kept a while as a
viewer option for A/B, removed the same day). Low is our lighting at
`Detail::Low` (`--detail low`): the sun maps at 1024 texels (search 8, soft 2: the same reach in metres), the cloud march
16 steps and 3 toward the sun (32, 5; drawn once since the cache), GTAO 1 slice of 4 steps (2 of 5) (`LOW_DETAIL` in `gtao.wgsl` and
`cloud_volume.wgsl`); no grass, wet roads, windscreen or mirrors, as before; no live reflections (user, 2026-12-03:
"Reflection updates" Off, `mirrors::Rate::OFF`, `--reflection-rate off`: the surroundings cube never drawn, so the car's
paint and glass reflect the probes baked at load, and the mirrors off; 0.15-0.25 ms outside the car, none in it). 1080p RX 9060 XT, GPU passes, best of 2
(`/tmp/night/low-preset/README.md` on the dev machine), retail-look Low / new Low / Medium: 580 chase 3.85 / 6.24 /
6.90, Luceram heavy rain cockpit 2.83 / 4.29 / 5.58, Gabiria night chase 4.91 / 6.05 / 7.39, 621 heavy fog chase 3.92 /
6.36 / 7.13 ms (+23 to +62 % over the retail look). `Detail::Low` saves 0.26-0.87 ms against `high` (cascades and
lamp shadow half, clouds -35 %). The rest has no knob: the sun mask's full depth prepass 0.3-0.8, the lit stage shader
+0.4-0.75, the post pass's froxel march +0.3. Render scale 75 % (not in the preset) leaves +0.3 to +1.9 ms. Medium,
High and Ultra byte-identical before and after; the retail look by the viewer option byte-identical to the old Low.
Trial variants (2026-12-03; the user took the first into Low as Reflection updates Off, dropped the second): Low without
the surroundings cube (paint and glass reflecting the baked probes) and without the sun's maps (no cascades, far or
world layer, so no sun mask, its prepass or GTAO; the mirrors' no-mask path). GPU ms, same 4 scenes, Low / no surroundings / no sun maps / both: 580 6.24 / 6.07 /
6.12 / 5.87, Luceram cockpit 4.30 / 4.30 / 3.89 / 3.88, Gabiria night 6.08 / 5.85 / 7.05 / 6.85, 621 fog 6.36 / 6.19 /
6.10 / 5.97. Without the prepass the overdraw's shading comes back (the night scene pass 3.11 to 4.43, the lamps' shading).
Without the sun's maps the retail stages do not get their baked shadows back: everything counts as sunlit (no tree,
bank or car sun shadow; the occlusion and sky shading stay), and the cockpit's dash loses the sun through the glass and
its contact shading.

### Performance log (2026-10-26)

Launcher General > Advanced "Performance log" (`perf_log = on`, default off) passes `viewer --perf-log <files folder>/logs`
(`perf_log.rs`, `profile.rs`, `bin/viewer/perf.rs`; both document the files, spans and timestamp modes). Two files
per session, named by the start in UTC: `perf-<YYYYMMDD-HHMMSS>.log` and `.trace.json` (last 600 frames, written at
exit, so a killed viewer leaves only the `.log`).
- `viewer --frames N --perf-log DIR` logs the offscreen frames too (header `present mode offscreen`). Frames are
  byte-identical with it on (1080p `--enhance all` screenshot `cmp`). Overhead median +0.08 ms a frame (45O, 7 runs,
  640x360 and 1440p). Untested without a display: the window path (`App::frame` spans, `Renderer::end_frame`
  after the present's submit).
- `viewer --replay FILE --video OUT --perf-log DIR` logs each rendered frame of the replay offline (header `present
  mode video`): a live drive's spikes at any size without the window (each frame is read back, so the GPU clocks
  lower than live: compare runs with each other only).
- Live, the summary counts from the race's first go (`perf_log::mark`, a `t=…s go` line): the loading, the start
  orbit and the countdown stay in the lines a second only. The summary has p99.9 beside p99.

Scene pass at 4K (2026-11-05, Loch Ard 127 wet chase `--at 6750`, 6.0 ms steady): pixel-bound (2.3 ms at 1080p:
about 0.8 ms geometry, 0.72 ms a megapixel). Skipping draws' shading after the prepass: alpha-tested (foliage,
grass) 2.1 ms, opaque 1.3, blended under 0.1, the clouds' march 0.2; the rest is the prepass, the sun's mask and the
sky. Dense grass costs 0.9 ms on 580, 0.3 on 127. The stage's pixel shaders hold 72-84 VGPRs (radv
`RADV_DEBUG=shaderstats`: 18-20 waves a SIMD). Tried and dropped: the prepass sorted opaque first and front to back
(no change).

Cuts at 4K (2026-11-06, each byte-identical; RX 9060 XT radv, medians of 3 interleaved offscreen runs): a crown's
pixel works out only the crown's sun share and any other pixel only the shadows' (both were computed, each a 9-tap
filter: 580 scene -0.15 ms); inside the cascades' reach the world layer's filter is skipped (`mix` at 1: Odry scene
-0.09, 580 -0.06); the post composite's per-frame terms (the rods' white, the glare's summed weights) come from
`cs_meter` (-0.03). The lamps' beams in the air take the rear lamps in 4 steps (`REAR_STEPS`, the headlights keep 12;
visual trade, for everyone): Loch Ard at dusk light shafts 0.61 -> 0.40 ms, a night chase in heavy fog within 3/255.
Measured and dropped: the baked light map read only when used, the march's shade-only steps
skipped past `GLOW_REACH`, GT7's second ICtCp intensity alone (all no change: the compiler or the scene already had
them), the glare chain's taps (pass overhead and the 4K read dominate). Where the time is, 580 grass chase: terrain
detail 0.24 ms, the stage's own light 0.17, fog 0.11, the sun share 0.07; post 0.95 ms (tone curve 0.27, glare chain
0.33, sharpening 0.07); TAA 0.8 (bandwidth: two half-float writes a pixel); light shafts' march 0.52 (the shade-only
steps 0.13).

CPU frame (2026-11-06; RX 9060 XT radv, 32 threads). Measure the live CPU with a replay video (`viewer --replay FILE
--video OUT.mp4 --video-span 20,28 --perf-log DIR`): it runs the window's scene update and render each frame, and its
spans match a live log (finish scene commands 0.9 against 0.82 live). Offscreen `--frames` queues frames without a
wait and shows 2.2-2.4 ms. Where the live CPU went (user's 4K Loch Ard 127_N wet cockpit drive), mean ms:
- Scene update 2.84: the glass's drops 1.1 (sim 0.54, layout 0.40, upload 0.18), the car's moving parts 0.7 and the
  characters' skinning 0.6 (about half each the upload into staging memory), particles 0.43.
- Render 4.13: grass streaming 1.0 (copying 5-8 MB of rebuilt tiles a frame into staging memory while driving, at the
  bus's rate: copying in parallel did not help), the wait for the shadow thread 0.8 (it started only after the frame's
  preparation, and the mirrors waited for it).
- The input and live-state spikes (p99 4.2, p99.9 6.7): the frame thread locked the sound mixer's mutex (the
  H-shifter's grind every frame, each sound step), and the audio callback holds it for a whole block's mix.
- 2026-12-17, 580 drive replayed (`--video-span 60,80`, 1440p Ultra, dense grass), main thread mean ms: scene update
  1.6-1.8 (the car 1.2-1.35: crew skinning 0.25-0.44 and its upload 0.1-0.17, moving parts placed 0.27-0.31 and
  uploaded 0.16, glass 0.15-0.28; particles 0.23-0.25; characters 0.08, p99 1.0); render 3.1-3.4 (finish scene
  commands 0.65-0.84, mirrors 0.73 in the cockpit, submit scene 0.28-0.41, frame setup 0.74-0.81 of which grass
  streaming 0.68). Grass streaming scanned dense grass's whole square of reach (79 by 79 tiles) every frame; it now
  looks at the field's tiles listed within reach and 16 m of where they were listed (`Made::listed`, `tiles_near`, the
  same tiles in the same order): 0.70 to 0.17 ms (p99 0.68, the listing every 16 m). Spans `world: ...`, `car: ...`,
  `crew: ...`, `parts: ...`, `frame: setup`, `frame: grass`, `frame: prepare`.

Kept, each exact (4K and 1440p shots byte-identical). Replay-video medians of 3 interleaved runs, render mean / p99:
- The sun's maps are recorded from the start of `render()` and submitted with the first mirror. Loch Ard cockpit:
  1440p 4.57 / 6.18 -> 3.92 / 5.43, 4K 5.12 / 7.35 -> 4.48 / 6.18; the wait 0.65 -> 0.04. The dry chase (no mirrors)
  is unchanged.
- The grass worker stages its tiles in buffers of their own (`grass::Filled::staged`), so the frame only records the
  copy. Loch Ard: 1440p 3.96 -> 3.24, 4K 4.67 -> 3.58; dry 21 chase: 1440p 3.59 -> 2.90, 4K 3.92 -> 3.10.
- The mixer's commands go through a queue that the callback takes before each block (`rbr-sound` `posted`). The
  samples are identical (`posted_commands_play_as_applied`). Not measured live yet.

Measured and dropped:
- The characters, the car's parts and the glass's panes over rayon: means -0.1 to -0.3, but scene-update p99 went from
  2 to 6-14 ms.
- Skipping redundant pipeline and bind group sets in the stage passes: no change (wgpu's cost is per draw).
- Recording the scene's prepass and opaque draws in 2 or 4 passes of their own on threads (2026-12-11, USA 01 forest,
  4190 draws): the render thread went from 8.3 to 9.2-9.5 ms, the threads' own time from 4.3 to 5.4-9.3: wgpu-core's
  encoding does not scale across threads.

Multi-draws (2026-12-11, `Renderer::record`, `meshes::scene_args`): a stage pass's run of draws of one state (pipeline,
draw group, buffers, layer) is one `multi_draw_indexed_indirect`, its arguments written each frame into one buffer
(`SCENE_ARGS`, 131072 draws; that view of Tossa takes 34,000; the occlusion cull runs over the frame's own count; past it, or without `INDIRECT_FIRST_INSTANCE`, the draws go one by one as before). The prepass was sorted
by state already; the main view's opaque draws that test against its depth are now sorted the same way, the rest
keep their order (runs only). A converted stage's draws are a material's cells: USA 01 4099 prepass draws of 279
states and 4056 opaque of 260, Poland 01 6341 of 933 and 6298 of 914, RSF Gabiria 365 of 67 and 316 of 45. Offscreen
`--frames 150` at 1080p ultra, render thread mean and frame: Poland 01 10.96 to 8.43 ms and 11.1 to 8.6 ms (finish
scene commands 4.80 to 2.14), USA 01 8.29 to 6.75 and 8.8 to 8.7 (the GPU's scene pass is 8.7 ms there: 9.7 M
triangles, 6.5 ms at 960x540), Gabiria 2.67 to 2.62. wgpu's indirect validation (on in release) costs 0.15 ms of it
(`WGPU_VALIDATION_INDIRECT_CALL=0`); left on. Shots: 4 RSF shots byte-identical (rain cockpit, night, snow, day
cockpit); converted stages differ where two opaque surfaces are coplanar, whose later draw wins (Joux Verte 197
pixels over 2 %: a post and a spectator; Panzerplatte 11, Nordschleife 3, Ghymno 2 and Poland 01 none). The cube
faces and mirrors batch runs in their order only (surroundings cube face unchanged, 1.17 ms on USA 01).
- A lookup for the grass ring's held tiles: under noise.

CPU frame on a converted stage (2026-12-14, DiRT Rally 2.0 Spain 01 replay video at 3440x1440, the bench's
arguments, medians of 3 interleaved ABBA runs; the machine was shared, load 5-15): render 9.19/22.67 to
6.14/11.84 ms (mean/p99), scene update 3.35/14.08 to 3.21/10.86. Inside render: motion 0.75 to 0.01,
screen reflections 0.67 to 0.02, scene 1.68 to 1.43, surroundings cube face 0.46 to 0.34, mirrors 0.95 to
0.88, finish scene commands 1.42 to 1.37. Kept, each exact (Spain 01 cockpit at 24 s and 40 s and chase at
30 s, Gabiria cockpit at 24 s and chase at 30 s, all byte-identical before/after):
- The motion pass and the screen reflections scanned every mesh (37,000 on Spain 01) each frame, the motion
  with a hash lookup per mesh. `Motion` keeps the meshes given or placed (`moving`, ascending; one that no
  longer moves is passed over by the same test as before) and `draw_reflections` looks at `Renderer::reflecting`
  alone (the meshes with a water, wet-road or paint draw as first built: a superset, each draw still filtered
  as it was). `Motion::given` reuses its positions buffer.
- `draw_scene` gathered each segment's items in separate walks over the shown meshes (the prepass fold, the
  lit meshes, five segment lists and two partitions): one pass now, each segment in the same order, the same
  stats. `shown_of`'s per-mesh draw scans are [flags](meshes) taken at build (`shade`, `close`, `far`), its
  visibility-cell terms are taken once a view, and it no longer measures a box's centre twice.
- `record` sets only the pipeline or bind group a run changes from the previous run's; the reflections' loop
  likewise. A run's state is unchanged, so the draws are too.
- The glass's `merge` and `flow` keep their scratch vectors between steps.
Measured and dropped: skipping whole grid cells by their union box in the main view's frustum test
(`mesh_grid`, the main view's list): scene 1.56 to 1.79 ms on Spain 01 (the brute-force early-exit test over the still
boxes is cheaper there). Left: `finish scene commands` (~1.3 ms) is the scene encoder's `finish` over its
commands; a render bundle would only move that cost unless the draw list repeats, which a moving car's does
not. The glass's drops layout and film corners (~0.5 ms in heavy rain) recompute per frame from the car's
pose; the model-space corner places are static and could be kept, for a few hundredths.

GPU scene and sun-map pass breakdown (2026-12-14, offscreen `--frames 60 --profile` at 3440x1440, bench options, Fiat 131 cockpit
mid-drive `--at 6000 --at-periods 5`, RX 9060 XT radv). The GPU runs in two clock states run to run, not by build: the same
build gives scene 3.6 / sun cascades 0.86 ms or 6.7 / 1.3 (every pass about 1.85x, motion 0.10 or 0.14); interleaving does not
cancel it, so compare only runs in the same state (volumetrics 0.12 ms is the fast one) and take enough runs to get several. Fast
state, Gabiria 450 rain: scene 3.6 ms = stage and car shading 1.8 (a one-texture shading path: scene 1.8), the sun mask 0.29, GTAO
0.25, the occlusion pyramid under 0.04, the rest prepass and geometry. Sun cascades 0.86: the first cascade's depth range
(`ShadowRange::sun`, 4096) about 0.14 (cells 0.09, the two spreads 0.05), the rest the depth draws.
Tried and dropped (all screenshots byte-identical on 450 rain cockpit and DR2 Spain 01, but no gain): the range at 8-texel
cells and worked out over the first cascade's projected slice alone (the slice fills most of its own map: -0.04 ms in the
slow state, within noise); the mask's range shortcut also before `overcast_filter` (the range's reach covers its 9 texel taps:
scene 3.59 against 3.61, noise; the bench has no overcast path to hit). Not tried: trades on the mask or GTAO (half-size mask,
fewer slices), stage shading registers.

### GPU survey (2026-12-16)

A stage timed at fixed cameras (2026-12-25; the viewer's serve command `time`: a view drawn 60 times with the GPU's
stages; 1440p, heavy cloud, dense grass, no car or mirrors). Mean of nine views of the Playground 6.78 to 5.51 ms, of seven
of Helette (580) 5.04 to 4.79, of four of Theux 5.27 to 4.64 and of DiRT Rally's Greece 5.32 to 4.97; an AC stage without
these layers and grass unchanged to the byte. What gave it:
- The ground's layers (`layered`) read only the materials with weight at the pixel (the same picture), their wide second read at
  one mip: 0.2 to 0.3 ms.
- An atlas's grass is thinned by the angle it is looked across at (`SKIM`) and stands as one card facing the eye past 45 to
  75 m (`LONE`): an open field asked for 1.1 million cards, over the buffer's 1,048,576, and hid the ground with twenty
  deep; 0.7 ms on the Playground. A card keeps its size (user decision 2026-12-02), the thinned ones fade by rank.
- The relief's rays read the height at one mip (`relief_height`), not along a grazing road's long footprint at each of the
  12 steps: 0.2 ms everywhere, the same stones in a 1:1 crop.

Where the GPU's frame goes, 16 scenes at 4K Ultra with the grass (RX 9060 XT, radv), each a reference shot drawn
offscreen back to back with the log on (`render-shots.py --size 3840x2160 --jobs 1 --args "--frames 600 --perf-log
DIR"`), the steady seconds' means (the log's first second and its summary tables mix in the frames read back). One run
each on a busy machine; a second run of five scenes came within 0.1 ms. CPU times not usable.
- `--frames --profile` reads every frame back, so the GPU clocks down: its times are about 1.9 times the steady ones
  (450 fly-by scene 11.4 against 6.0 ms). Good for a before and after pair, not as a frame's cost.
- The scene span's parts are spans of their own, `scene: ...` within `scene` (prepass, ambient occlusion, sun mask,
  occlusion cull, and inside the colour pass lit, opaque, sky, backdrop, blended: `Profiler::mark_in`, where the device
  stamps inside passes). GPU frame 10.3 to 20.5 ms; scene 3.9 to 8.7 everywhere, and at half the render scale 4.3 to
  1.3 (450 rain cockpit, 99 draws), 7.1 to 2.6 (DiRT Ouninpohja): fill. Its parts, 450 rain cockpit / 532 fog fly-by /
  Ouninpohja fly-by / 580 chase / 126 night chase: prepass 0.50 / 1.93 / 1.90 / 1.65 / 0.43, ambient occlusion 0.38 /
  0.62 / 0.60 / 0.42 / 0.61, sun mask 0.44 / 0.69 / 0.80 / 0.18 / 0.27, cull 0.06 to 0.09, lit (the car, the crew)
  1.62 / 2.14 / 0.54 / 1.71 / 1.17, opaque 1.17 / 2.90 / 2.95 / 2.38 / 3.40, sky and backdrop under 0.5, blended 0.01
  to 0.25 (0.80 at night).
- Sun cascades: 0.5 to 2.5 ms, but Ouninpohja fly-by 8.3 and Hafren cockpit 5.2; `--detail high` 8.3 to 3.3 and 580
  2.5 to 0.95. Not by the frame's size.
- Post 1.4 to 2.1 and the resolve 0.8 to 1.1 ms are the output's size: unchanged at half the render scale (post 1.51
  to 1.41). The particles after the resolve too (532 fog fly-by 2.61 to 2.40).
- By switching off: grass 1.0 to 1.4 ms, relief 0.6 to 0.7, screen reflections 0.3 to 0.6 net, mirrors 0.4 (450
  cockpit), the resolve and what hangs on it 1.3; `RBR_OCCLUSION=off` 580 chase +0.14, Ouninpohja -0.05 (nothing
  either way in these two views).
- The lit draws at half the render scale: in the cockpit fill alone (1.62 to 0.46 ms), outside the car about half stays
  (580 chase 1.71 to 0.98, 532 fly-by 2.14 to 1.25; the prepass there 1.65 to 1.07, the opaque draws 2.38 to 1.00).
  Not the roadside's people nor the co-driver (`--no-roadside`, `--no-codriver`: lit unchanged to 0.01 ms), so the car
  itself; its triangles are few (a whole 450 fly-by frame holds 149k). Not explained: a dense mesh under a costly
  fragment shader (triangles of a few pixels shade whole 2x2 quads) would behave so.
- Ouninpohja's cascades by layer (`--profile`, so the clocked-down times; Ultra / High): the first 7.94 / 3.27 ms, the
  second 6.38 / 1.74 on its turns. Two to four times for four times the texels: fill.
- The car's lit draws outside the car are its fragment shader: texture only (`PERF_SHADE` 1) 580 chase 1.71 to 0.45
  ms. By term switched off: `lit()` 1.20, the coat 1.58, the surroundings 1.55, the car's shadow 1.63, the ground
  bounce 0.83, of which its two lookups under the car (`car_shadow`, `car_contact`) all but 0.01.
- `car_ground`: those two lookups drawn once a frame into a 256 square of 16 m about the car, read by the bounce.
  Lit 580 chase 1.71 to 0.89 ms, 532 fly-by 2.14 to 0.97, 126 night 1.17 to 0.60, the cockpit unchanged; GPU frame
  14.99 to 14.15, 17.58 to 16.38, 12.66 to 12.07; the map itself 0.03. Eight reference shots at 1080p byte-identical.
- Ouninpohja's cascades (8.35 ms) are the cut-out read's memory, not fill: the cut-out casters without their fragment
  stage 1.24 ms; the alpha read 3 levels coarser than the map texel's footprint 3.11; `SUN_ALPHA_FINER` 3 (as
  shipped) / 2 / 1: 8.35 / 4.85 / 3.66. At 2 and 1 the crowns' gaps fill (Panzerplatte's road dapple, Hafren's
  forest floor visibly darker; RMSE to 0.017 and 0.033), so not taken.
- `sun_cut`: each cut-out texture wider than 1024 gets its alpha again in one channel, every level holding one texel
  in 8 of the level 3 finer, so `fs_sun` reads the same finer texels side by side (nearer casters, under the mask's
  first level, read the texture as before). Cascades Ouninpohja 8.33 to 3.66 ms, Hafren 2 cockpit 5.24 to 1.95,
  Vargåsen 1.59 to 1.12, 580 chase and BTB Chevron unchanged; the texture phase of the load within 0.1 s, the load's
  peak memory +0.5 to 1.3 GB while the levels decode. The stipple's texels differ from before (Panzerplatte RMSE
  0.033, a road crop's mean 0.4189 to 0.4175), the dapple's look kept by eye: to be judged in motion.
- Tried for the same, not kept: a threshold per level keeping level 0's cut share (one for the texture: sparse crowns
  opened, the road lighter); the level's alpha as a kept share, dithered (the dapple washed to an even shade).
- Tried, no gain, not kept: the car's unused `shine` skipped (0.05 ms); the fog volume integrated along the view once
  and read with one tap (post -0.44 ms, the integrate pass +0.40 to 0.55); the cut-out casters in passes by depth
  from the sun (`Load` between; 1 / 4 / 12 slabs 8.35 / 8.98 / 9.05 ms).
- The CPU is not the limit: at 640x360 (the GPU's fill gone) the frame less the CPU's idle wait is 3.5 ms at 580
  chase (1986 draws), 4.4 Ouninpohja (2201), 3.8 Hafren 2 cockpit (3775), under 1 in the cockpit bench; the log's
  `encoding` includes the wait on the GPU. What stays at that size is the cascades (Hafren 2 5.3 of 8.0 ms GPU, 580
  2.5 of 6.0): they do not shrink with the resolution.
- The prepass's alpha read is not the cascades' problem (it reads at the screen's own level): without the read, the
  cards solid, 580 chase 1.65 to 1.41 ms, Ouninpohja 1.90 to 1.07, part of it the solid cards' occlusion.
- M3 Pro, 1080p, `--profile` (2026-12-16): post's parts are spans (`post: ...`): fog march 0.84 ms, the fogged
  frame's copy back 0.25 (gone: the meter, the glare chain and the composite read the fogged target, byte-identical;
  steady frames within noise there), meter 0.22, glare chain 0.86, composite 0.77. The car shadow's: depth 1.3 to 1.5
  (the map at 1024 or 2048 alike), range 0.36 to 0.94, ground 0.36 to 0.51. Its depth is the car's vertices: Clio
  Rally3 708k triangles, 208 Rally4 598k, Fiesta Rally2 241k, i20 194k, AC quattro 83k, impreza95 29k, each drawn in
  both shadow layers, the prepass, the scene and the motion pass (motion 1.15 ms with the Clio or the 208, 0.45 with
  the quattro).
- CPU, M3 Pro (samply, 129 golden chase Low, 3643 draws, 4.99 ms a frame with the GPU idle): of the main thread's
  busy time in `render_view`, 65% is wgpu's `encode_render_pass` (bind groups 27%, indirect draws 14%: Metal has no
  multi-draw, wgpu-hal loops), `draw_scene` 24%. The sort keys as integers, cached or not: 4.99 to 5.14 ms, not kept.
- Open: AC Joux Verte chase 19.4 ms with 5.6 outside every span at 4K; at 640x360 its frame is 3.3 ms, so GPU work
  that scales with the resolution and has no span.

### Benchmark (2026-11-02)

`scripts/bench.py`: the autopilot drives the worst case live, fullscreen, every option at its most, frame rate
uncapped, force feedback off; the perf log times 90 s from the go (`viewer --quit-after go+90`); median of 3 runs,
`--compare OLD_DIR`. The scene was chosen on cachy (RX 9060 XT, radv, 4K): offscreen `--frames 60` cockpit mid-drive at
1440p, Gabiria (450) in heavy rain 11.97 ms drawn, Helette (580) rain 11.43, 580 day 9.82, 417 night rain 9.23, 621
rain 7.57, 417 rain 7.25, 417 day 6.24, Peklo (133) snow 5.82. Live, one run each: 450 rain 54.7 fps (1% low 42.2),
580 rain 56.2 (44.1); 580 costs more CPU (scene update 8.1 against 6.1 ms), 450 more GPU (screen reflections 6.3 ms).
Cars on 450 rain at 4K: Fiat 131 19.37 ms, Clio Rally3 18.08, GC8 18.14, Fiesta Rally2 17.77, Yaris 17.72, i20 WRC
16.94. So: 450, heavy rain, 10:00, Fiat 131 Abarth, cockpit. Baseline (cachy, 3840x2160, Mailbox: radv on niri offers
no Immediate): 54.7 fps, 1% low 42.2, 0.1% low 35.5, p50 18.26 ms, GPU 17.93 ms (GPU-bound), 1535 m driven.
It needs a display output on (2026-11-08, sway, monitor asleep: `swaymsg -t get_outputs` empty): fullscreen then
draws 1920x1080 to no screen, a `--size` window comes out 1x1 (bench.py fails the run), and a window whose output went
away mid-run stopped drawing and never quit (bench.py ends a run after 420 s plus `--seconds`).
Exact shader trims (2026-11-26, bench at 1920x1080 with no output on; GPU ms 450 / BTB 1926655 / AC 1333662 / DiRT
1060170, 38 reference shots byte-identical):
- `probe_cells` once per point (`surroundings`, the cabin's window light), `surrounding_in` samples: `cell_probe`'s
  loops are not merged by the compiler; 8.00 / 6.44 / 7.24 / 13.25 to 7.47 / 6.20 / 7.01 / 12.22.
- `car_cells()`, the car's probe cells memoised per pixel for `reflected` and the cabin: to 7.31 / 6.11 / 6.92 / 12.08.
- `cabin_light` skipped under the day's light unless the scrape takes it: scene pass -0.04 ms on each.
Pacing and latency (2026-11-02): the perf log's `frame change` row (each frame's time against the one before) and
`RBR_LATENCY=frames`' "any input -> on screen" (from every ms of the drive from the go until the first frame that read
input after it was on screen, by Wayland's presentation feedback). SwayFX 0.6 (sway 1.12), same machine and scene, one
90 s run each:

| Present | fps | 1% low | pace ms | latency p50 / p95 ms | shown / discarded | present -> on screen p50 |
| --- | --- | --- | --- | --- | --- | --- |
| mailbox | 54.7 | 35.5 | 11.05 | 81.6 / 102.3 | 2735 / 2739 | 51.0 |
| fifo | 54.6 | 48.1 | 0.64 | 63.9 / 74.5 | 5465 / 0 | 36.7 |
| immediate | 54.6 | 35.5 | 11.24 | 64.7 / 85.7 | 2769 / 2701 | 34.0 |

Under sway, Mailbox and Immediate alternate 10 and 23 ms frames (`vkQueuePresent` blocks every second frame) and the
compositor shows every second one (about 27 fps on screen); FIFO shows all, evenly, with the lowest latency. Off
(30 s runs): VRR and SwayFX's blur and corners changed nothing. Under niri, Mailbox paced evenly (2.1 ms; the wait in
`acquire` each frame), latency not measured yet. FIFO's 37 ms from present to screen is the two frames in flight
(`desired_maximum_frame_latency` 2) of a GPU-bound loop: what a just-in-time frame start would take out.

Frame pacing (`bin/viewer/pacer.rs`, `--pacing on|off`, on): frames start no faster than the GPU finishes them, the
period moved each frame by a tenth of the gap between the GPU finishing the last frame and this one's submit missing
0.5 ms (`Queue::on_submitted_work_done`, a thread polling every 0.25 ms); a CPU-bound loop is left unpaced. Same scene
and sway, one 90 s run each, paced:

| Present | fps | 1% low | pace ms | latency p50 / p95 ms | discarded | present -> on screen p50 |
| --- | --- | --- | --- | --- | --- | --- |
| mailbox | 54.2 | 48.1 | 0.14 | 37.9 / 47.5 (81.6 / 102.3 unpaced) | 17 | 18.2 |
| fifo | 54.1 | 48.1 | 0.14 | 38.0 / 49.4 (63.9 / 74.5) | 0 | 18.2 |
| immediate | 54.2 | 48.1 | 0.14 | 36.7 / 47.0 (64.7 / 85.7) | 4 | 17.9 |

The rest is the frame: half a period's wait for the next input read (~9 ms), input read to submit ~10 ms (the live
answers, scene update, encoding), the GPU's 18 ms. Not measured yet: niri, Windows.

macOS (2026-11-02, M3 Pro, 120 Hz ProMotion, fullscreen, fifo, one 15 s run each): the bench scene, GPU-bound, 18.5 fps
unpaced, 18.1 paced; present -> on screen p50 101 to 56 ms, any input -> on screen 133 to 91. Refresh-bound (a light
drive: `--render-scale 0.25 --weather dry`, reflections, mirrors and AA off; GPU ~14 ms, 57 fps): the pacer leaves it
(the GPU idles) and frames queue: acquire wait 12.7 ms, present -> on screen 29.6, any input -> on screen 42.6;
`--max-fps 60` takes the queue out (acquire 0, 18.8, 32.0, judder p95 8.2 to 5.5 ms). Fullscreen ProMotion adapts its
refresh: unpaced frames land on the 120 Hz grid, capped ones on a 4.17 ms one (12.5 and 20.8 ms gaps), so pacing to a
fixed refresh grid does not hold there (the refresh pacing below got 37-42 ms): it is off on macOS.

Refresh pacing (`Refresh` in `pacer.rs`; Linux, fifo, Wayland's presentation feedback, while the GPU's period is 0):
frame starts locked to the refreshes they go on screen at, whole refreshes from the newest frame on screen, each
started so its CPU and GPU time (p95) ends 0.5 ms and a learned `extra` before the refresh it aims at (sway settles at
6-10 ms, its compositing deadline). A late frame behind the last skips a refresh, one late alone adds a quarter refresh
to `extra`. It stands aside while a frame's CPU or GPU p95 does not fit in a refresh (locked to every other refresh the
GPU would idle and its period never take over), and for good on a variable refresh: two frames on screen over 1 ms
from whole refreshes apart (sway's adaptive sync up to 8 ms; a fixed refresh 0.4 at most). Sway, 60 Hz, VRR off, a
light drive (`--present fifo --render-scale 0.5 --reflections off --mirrors off --anti-aliasing off --detail high
--weather dry --no-particles`, GPU ~7 ms), 3 runs of 90 s, median:

| | fps | 0.1% low | latency p50 / p95 ms | present -> on screen p50 | judder p95 / max | acquire wait |
| --- | --- | --- | --- | --- | --- | --- |
| unpaced | 59.7 | 59.7 | 58.5 / 66.0 | 33.6 | 1.40 / 2.0 | 0.03 |
| paced, before refresh pacing | 59.7 | 59.7 | 58.5 / 66.0 | 33.6 | 1.40 / 1.9 | 0.03 |
| refresh pacing | 59.6 | 57.2 | 27.8 / 35.7 | 14.5 | 1.38 / 17.9 | 0.03 |
| unpaced, `--max-fps 60` | 59.2 | 59.7 | 29.7 / 41.4 | 15.7 | 1.40 / 18.0 | 0.03 |

No frames discarded. The cost: a frame repeated every minute or two (a GPU or CPU spike past the margin, which the
unpaced queue hides). The bench scene (GPU-bound, fifo, paced, 3 x 90 s): 54.7 fps, 1% low 48.1, latency 43.9 / 58.1
ms, as before (54.8, 46.1, 44.2 / 58.2); the handovers to the GPU's period need the frame's own CPU and GPU time, not
its start to GPU done (which counts the wait behind the last: a 48-82 ms frame at each). VRR on (30 s): stands down, as
before (58.2 / 65.8 ms); without the stand-down 58.0 fps, 1% low 54.8 against 59.7 (the frames chase their own grid),
latency 21.7. Not measured: niri, a display over 60 Hz.

Judder (`RBR_LATENCY`'s "judder": how much the shown step's age on screen changes from one shown frame to the next): an
answer comes every 7 ms of game time, so drawn at its answers the car moved on by 0 to 7 ms more or less than the
screen did (up to 19 cm at 100 km/h); the pacer changed none of it (p50 2.8 ms on and off). Live play draws the car at
the physics' newest step (`playback/lead.rs`): the answer's pose moved on by its velocity and turned at its last turn
rate, at most 15 ms; the body, wheels, shadow, glass, mounted views and the chase's shift take it, the particles, tyre
marks, fences and sound keep the answers. Same scene, sway, FIFO, paced, 30 s: judder p50 / p95 / max 2.73 / 5.23 /
7.65 to 0.59 / 1.65 / 4.80 ms, the shown step 30.1 to 26.9 ms old on screen (p50).

`--frames N --profile` prints per-pass medians. Texture packs (`bin/texture-pack.rs`, never committed):
`viewer --textures <dir>/pack` reads them, the car's after its dials are made (dial faces keep theirs). The compact
`realesr-animevideov3` beats `realesrgan-x4plus` on retail liveries and signs (cleaner flat edges, 1024 livery 4.0 vs
20.7 s; RX 9060 XT, 2026-10-26); both garble non-Latin sign text. Cap 4096 (the default): Fiesta R5 28 s, 257 MB
against 79 s, 833 MB at 8192, its livery text as sharp but the smallest line.

Load-time upscaling (`upscale.rs`, ours): `viewer --upscale-textures DIR` (the launcher's "Textures: upscaled",
`upscale_textures`; DIR `<player folder>/Upscaler`, filled by the launcher's "Download upscaler…") upscales the
car's and the stage's textures with Real-ESRGAN General WDN v3 4x (halved for 2048 sources, 4096 at most),
after the car's dials are made, cached by the source file's SHA-256 as the DDS file in gzip (`.dds.gz`, 2026-11-13:
0.41 of the size over 120 files, a 4K Fiat 131 cockpit's 68 textures 1.2 GB to 523 MB, its shot byte-identical; a
plain `.dds` of an older build is packed when a load reads it, and all of them by the launcher while no viewer runs,
at its start and after each drive, over half the threads: 400 files, 3.3 to 1.5 GB in about 1 s; `work-*` folders and
part files over a day old are removed). The Graphics page shows the cache's size with "Clear…" (user, 2026-11-13: no
eviction by age). Model choice (10 tried): WDN v3 (~4.4 s for a
1024 livery) crisper on lettering than UltraSharp and Nomos8kSC (both ~14 s) with the grain kept; animevideov3 and
digital-art flatten grain, digital-art and x4plus invent letters. ACCENT 7 textures 17.2 s first, 0.2 s cached;
stage objects ~25 s first; the ground's atlases 8 to 14 s more. Cached, a stage loads in under 1 s more. The
backdrop and the course tape showed no difference. Missing textures go through one run of the binary over a folder:
track-41_M with ACCENT 73.6 s before, 27.0 s (2026-10-26). Tried and dropped: shrinking 2048 sources to 1024
before the 4x (4.9 s; smears them).
Dial textures (the cockpit of a car with an RBRHUD gauge pack, `Image::Dial`) are upscaled too (user's call,
2026-11-01), from the car's own texture's size: RBRHUD's 13 bases larger than their car's (the Clio Rally3's 4096
against 2048) are smooth resizes of it, their finest octave 0.45 to 0.71 of the car's detail. The needles and
displays keep the pack's texels, scaled to the target's. Clio 4K cockpit: edges crisper, the dash's grain smoothed,
the small switch labels garbled. Reference cockpits 0.35 to 2.86 % RMSE, upscale off byte-identical; the target
gets the base's mip chain (+21 MB at 4096, the dials redrawn into every level: a Clio redraw 0.92 ms GPU against
0.60, `--profile` with the dials redrawn each frame).
A pack's base without mip levels (139 of the 150 community packs) gets a chain at load, as the car's own textures do: one level
aliased over the whole cockpit where the upscaler did not replace it (2026-11-01).
Past a face's first draw, the levels its largest region is under 8 texels in keep its last whole draw (`SMALLEST`); a
face's textures with one file and one base share a target: the Fiat 131's redraw 26 passes to 8 (dials span 0.081 to
0.024 ms, 2026-11-02). A Fiat 131 cockpit `--sequence 4` (redraws past the first) byte-identical; 6 reference shots
as before (the M3 E30 cockpit, rain and snow ones vary run to run with either build).
In a frame at least 1800 high (`--size` times the render scale) the in-car view's textures go to 8192, not 4096
(`upscale::INTERIOR_MAX`, user's call 2026-11-01): at 4K the Fiat 131 Grp4's 4096 dash is about 0.8 texels a pixel,
at 8192 its gauges and dash fabric are sharp; its 4096 pack base is upscaled 2x (4x, halved). Cached in a folder per
largest side; up to 90 MB per texture unpacked, a gauge cockpit's `RGBA8` target about 350 MB of GPU memory. The Fiat's
first 4K load 128 s (five 8192 interior textures).
The stage's backdrop textures (those only the sky layer draws, not the clouds) are upscaled too, to 8192 at any frame
size (`upscale::BACKDROP_MAX`, user's call 2026-11-01): the panorama strips span a whole turn (462 Odry's 4096x512,
337 Torre Vecchia's `land_mo` 4096x256), so a 4K view of them was magnified about 6x. Textures shared by the backdrop
and the ground take the ground's 4096.
A stage's textures are upscaled only where that sharpens what the road sees (`upscale::stage_plan`, `upscale/need.rs`,
2026-12-11; rules of 2026-12-28, user: the first load's time counts, about 4 s a megapixel upscaled on an RX 9060 XT).
Per triangle its texels per metre against the pixels per metre of a frame `--size` high (not times the render scale:
the temporal upscale samples for the frame) at its distance to the driveline 1.2 m up (at least 1 m and its draw's near
level of detail; a large triangle in pieces), 50° horizontal at 16:9, times 8 for the -3 biased near ground, weighed by
its area over that distance (the screen area it covers, over the road it is seen from). Kept as they are:
- a texture magnified at most 1 or a blur even 4x as fine (`COARSE`, 32 times in a 2160 frame, bias aside) over more
  than 3/4 of its screen area (`SHARPER`): the ground's colour maps at 0.5 to 4 m a texel;
- one sharpening under 0.05 % of the whole view per megapixel (`WORTH`): most props of the converted stages;
- what only multilayer materials draw (colour map, weights, details), normal and highlight maps, the grass's pieces.
2x (cache folder `-<2x side>`) where 4x sharpens under 1/4 further; no driveline, the backdrop's and textures no
measured triangle draws are upscaled as before. What sharpens most for its size goes first while what they add fits 3 GB
of GPU memory (`upscale::STAGE_BUDGET`; user's calls 2026-11-18, and 2026-12-11 the added memory, not the total); its car
and cockpit are upscaled either way. The launcher's Stages page says a stage is partly upscaled past the budget from its
files alone (`upscale::folder_added`, from `Textures.zip`: all files at 4096; 0.1 to 0.6 s a large stage, on a thread).
2160 frame, textures upscaled before / now, added GB now, plan time: Theux 702/14 +0.06 0.4 s, Spa 924/3 +0.01 0.5 s,
Crequy 2025 1293/148 +0.8 2.3 s, Thizy 1373/169 +0.9 1.3 s, Nordschleife 169/17 +0.1 0.9 s; 16 retail stages lose 0 to 2
of their 11 to 36. Until 2026-12-28 the most magnified triangle decided and went first, so the coarsest maps took the
budget, `.png` ones too, which are never upscaled.
Not packaged: the download takes Real-ESRGAN v0.2.5.0's release zip (macOS universal, Linux and Windows x86_64; none for ARM Linux) and the
model's ncnn files from upscayl/custom-models at 500e6a0, each checked by SHA-256.

### Mesh grid and the car's moving parts (2026-12-13)

DiRT Rally 2.0 Spain 01 live (autopilot, cockpit, i20, dry 10:00, every option at its most, 1688x1356 window, RX 9060 XT)
was CPU-bound: GPU busy about 7.5 ms and idle 4 to 7 ms a frame, waiting for the main thread. Per frame the passes'
mesh loops over all 37,000 meshes cost the main thread the surroundings cube face's 1.37 of its 1.48 ms, the main
view's 0.9 ms, and the shadow thread 1.2 ms (replay of the same drive, `--perf-log` spans, since removed).
- `renderer/mesh_grid.rs`: the still meshes (bounds never given anew: the car's parts, crew, interactive props and
  characters mark themselves moved and are always looked at) in 128 m ground cells by box centre, boxes over 256 m
  always looked at. The surroundings cube, the probes and the mirrors look at the cells within their reach, the sun's
  layers at those under their map's box; the main view tests the still boxes, kept side by side, against its frustum
  before touching a mesh, and first whether any of the mesh's draws shows at its distance (`Still`, `Lod::range`): a stage with
  many plants holds a group for each level of detail in each cell. Assetto Corsa Rally's Tossa Sud, 288,000 groups, the
  view over the valley at 2.5 km (1600x900, i9-13900HX): 118,000 in the frustum, 13,000 of them shown; 135 to 61 million
  instructions a frame, 19.7 to about 9 ms drawn only, the same draws and triangles; the 48 reference shots unchanged (RMSE under
  2e-5). The rule (every box reaching the rectangle is listed) has a unit test.
- `Playback::apply` places the moving car parts (4 wheels of 6816 vertices, discs, steering wheel, hung doors: 39,000
  vertices) in parallel (rayon): `scene update` 2.28 to 1.82 ms.
- Replay spans, before -> after: surroundings cube face 1.60 -> 0.39 ms, sun cascades (shadow thread) 1.58 -> 0.74,
  render 8.24 -> 7.42, scene update 2.28 -> 1.82. Live, one 90 s run each: 82.1 -> 94.6 fps (frame mean 12.19 -> 10.58
  ms, median 11.84 -> 9.96). Frames identical (RMSE 0) with the grid on and off: the replay at 9 s cockpit and chase,
  and the shots `day-621-i20-cockpit`, `golden-532-fiesta-chase`, `day-joux-verte-037-chase`,
  `golden-dr2-north-fork-sierra-flyby` (the last two then with the Celica and the i20).
- Left: the main view's draw encoding (`scene` 2.2 ms) and `finish scene commands` (1.2 ms) grow with the draws;
  recording static draws once (render bundles) or on several threads is the next step, a larger change.

### The car's moving parts and the crew on the GPU (2026-12-17)

- Moving parts (`renderer/parts.rs`): wheels, discs, steering wheel, hung doors, wipers are given once in the car's model
  space as the body's parts are (again on new damage); each frame only a matrix, 32 slots in `frame.parts` (580's Porsche
  uses 14, past 32 the CPU places them). Instance index: bit 0 model space, bit 1 the car (motion pass), above it slot + 1
  (`placement` in `shader.wgsl`); the motion pass takes the previous frame's matrices (`Motion::drawn`). A rolling tyre's
  box is its round box about the hub (`round_bounds`): the rest box rolled grew the car's box by up to 0.12 m down and
  moved its shadow map (a strip in the rear-view mirror). In the model space they leave the sun's maps, as the body's
  parts do; none of 580's 14 has a draw that cast there.
- Crew (`renderer/skinning.rs`, `skinning.wgsl`): rest vertices and weights given once; each frame the palettes (CPU,
  pose and IK unchanged) and a compute pass before the frame's first submission writes the skinned positions, normals
  and cabin sky into the crew's own vertices, after copying the positions as drawn into the motion's previous ones (or
  just that, the frame after the last skin). Boxes: per bone the rest box of the vertices it weighs, placed by its
  matrix (at most 8 cm over the exact box). Test `the_crew_skinned_on_the_gpu_is_where_the_cpu_skins_it_and_inside_its_box`
  (`RBR_DATA`): the packed vertices skin to the CPU's within 1 mm, inside their box.
  The pass also zeroes the occlusion, sky direction and bounce the stage's bakes leave in those vertices (2026-12-24): the
  bakes take the crew for scenery at the stage's origin, and `cabin.wgsl` read their bounce as the cabin's, which drew
  red, orange and yellow-green patches on the gloves (still there with their texture plain grey, gone with this).
- 580 replay, 2560x1440, `--video-span 60,80`, mean / p99 ms, main -> after: chase `scene update` 1.76 / 3.68 ->
  0.81 / 1.55 (`car: parts` 0.56 -> 0.12, `car: crew` 0.60 / 1.84 -> 0.14 / 0.19), cockpit 1.60 / 2.49 -> 0.87 / 1.61;
  GPU frame within noise, the skinning pass 0.06 to 0.09 ms. Frames against main: at most a few hundred pixels over 10%
  in a frame (a tree's self-shadow, the held cascades' timing), none at the wheels or the crew.

## Lighting sheet

2026-12-20, selected lighting trials. Within 0.2 stops of target the meter eases small changes (12–58% less
exposure travel beyond the net change on four drives, peak gap 0.035 stops). Gravel pockets darken with wetness
using filtered relief. The main beam puts 15% into a wider lobe aimed 0.018 radians lower, keeping 89% on axis.
Scene pass 2.33 to 2.34 ms in Lucéram rain at 1080p, meter unchanged at 0.03 ms on Bois de Bie.

`scripts/light-sheet.py --a VIEWER [--b VIEWER] --out DIR [--quick]` (documents its views, hours, weathers and
summary) renders seven fixed views at 1920x1080 with `--enhance all` and writes one sheet per view and `summary.txt`
(mean, maximum and share over 8 and 32 of 255 of the a/b difference). The same binary as a and b differs on under
0.01% of pixels (a few up to 50 of 255: shadow and particle noise); judge by the mean and the shares, not the
maximum. Quick with two binaries: about 2.5 to 4 minutes.

## Daylight and colour (2026-12-21)

Cockpit, bonnet and bumper meter the same 128×64 forward view from the unadjusted seat, 75° across, aimed
4.6° down (`renderer::road_meter`). Once per frame the surroundings pass draws the stage with lamps and no car.
The histogram reads its colour, depth and inverse. Screen fog, glare, local highlights and glass stay view-specific.
Other cameras keep their screen meter. Across matched scenery patches the median cockpit–bonnet brightness gap
fell from 41 to 7 of 255 at Pirttikulma and 54 to 11 at Bois de Bie, but rose from 12 to 16 in Lucéram drizzle.
The clouds' passes go first in the frame (2026-12-22, `Renderer::draw_clouds`): drawn with the view's, after the road
meter, its first frame saw no cloud's shadow (every later one the last frame's), and a screenshot, whose frames share
one time and so keep the first's exposure, of a car in a cloud's shadow under broken cloud adapted to the sun: Sunny
forest and Sunny open bonnet 1310 and 2556 cd/m2 over a road of 576 and 811 (the screen meter 434 and 860), now 533 and
807; cockpits the same, 1.3 and 1.7 stops; clear and overcast scenes unchanged.

In the cockpit the road meter bins its light as seen through the windscreen: two faces' Fresnel at the meter's
angle to the pane (`car::cabin::pane_through`, about 0.8), so the eye adapts to the glass. Matched scenery patches,
cockpit against bonnet (of 255, before / after with neutral glass): Bois de Bie -11 / +3, Lucéram drizzle -16 / +4,
Pirttikulma -7 / +3, Wythop (Clio Rally3) -27 / +7. Bonnet and bumper unchanged.

Shadow side of the local exposure (2026-12-22, `SHADOW_FROM` in `post.wgsl`): where the broad light is more than 3
stops under `KEY`, 0.7 of the deficit goes back to the exposure, at most 3 stops, by day only (faded with
`LOCAL_NIGHT`); the broad light is held within 1 stop of the pixel's own either way, so the view out past a pillar is
not lifted. With the cabin's compression then at half its stops, day cockpits at luma 4 of 255 or under: 23-55 %
before, 11-45 % after (dusk 33 % / 34 %); bonnet views' scenery within 0.6 levels on average. From 2.5 stops it moved a sunny forest's
scenery by over 8 levels on 10 % of its pixels, so 3. Night cockpit unchanged (68.8 % / 68.4 %).

Overcast window light samples eight directions 30° above the horizon from the car's blended probes, relative to
open sky. Apply the 0.45–1 window factor before shadow fill, retaining the local overhead reference. Dark trim on
the Peklo Impreza and Bois de Bie Yaris lost detail when both overhead and window light compensated for trees.

Daylight reduces cabin fill near windows, moderates overcast saturation and shades foliage by visible sky,
with bright green crowns tending to 0.15 reflectance.

## Light audit (ours, 2026-12-22)

`viewer --light` (`renderer::Light`) writes beside a screenshot the light it showed: `<stem>.light.pfm`, the fogged
scene the composite reads in cd/m2 (RGB floats), and `<stem>.light.json` with the adapting luminance and its EV100, the
exposure, the day's sun (square on) and sky (on open level ground) in lux and the sun's elevation. Measured on the 10
reference scenes (cockpit, bonnet; chart in chase), against published values (`~/rerbr-dev/references/light`: USNO
Circular 171, Krochmann 1974, Darula and Kittler 2002, White 2017, Liu and Zhang 2025, Mefford and Flannagan 2003):

- Sun and sky: the direct sun 64.6 klx at 13 degrees and 106 klx at 51 (USNO 51-54 and 101); the sky on open ground
  5.4 klx at 13 degrees (4.5-8.5); clear at 28-51 degrees 8.0-9.9 klx (7.3-15). The "sunny" rows (broken cloud) 17.7,
  23.2 and 30 klx at 28, 37 and 51 degrees, about 0.83 of IES's partly cloudy sky (0.3 + 45 sin h klx, three times its
  clear one) and a modelled broken sky's 28 klx under an 81 klx sun (MDPI Appl. Sci. 11:9190, 2021): broken cloud gives
  more sky light than clear or overcast (CIBSE). Overcast 7.8-12.5 klx (Krochmann's overcast 11.7-16.6, a dark one 9).
- Adaptation: sunny open bonnet EV100 14.3 (sunny 15, hazy 14), but metered on the first frame's road without the
  clouds' shadow it stood in: 12.7 since (`draw_clouds`, above; the cockpit shares from 21-23 below took the old
  exposure); overcast and forest 10.6-11.2 (heavy overcast 12).
- Outside at a low sun is physical: the flat chart in the sun at 13 degrees within 0.3 stops of Lambert under the
  sun and sky; the gravel road an albedo of 0.11-0.14. The sun follows its height: Sunny open (621_M) with clear sky
  at 09:00, 13:00 and 16:00 (28-51 degrees), the flat chart within 0.9-1.0 of Lambert at 13:00 and 16:00, the road
  ahead an albedo of 0.12-0.15 and the grass 0.074-0.084 at each hour. Under the row's broken cloud the car stood in a
  cloud's shadow at all three (the grass 0.011-0.022, the sky's light alone), which first read as the stage's sun held
  fixed.
- The road through the windscreen 300-1500 cd/m2 by day (measured cabins: 400-2000). The cabin 4-8 stops under
  measured ones: roofs 0.0-1.3 cd/m2 in 8 of 9 day scenes, pillars mostly under 3, dash tops 0-320 (measured: dash top
  100-400, ceiling and lower dash under 100, the interior's bulk 80-200). Both terms: the cabin textures shade as
  albedos of 0.002-0.04 (luminance over `--debug-view cabin-light`'s irradiance; black plastic 0.04-0.05), and roofs and
  pillars take 0.1-2.4 % of the open sky's light (a cabin's centre 1-6 % of the outside's, White 2017), their bounce
  from the same dark albedos.

Cabin albedos lifted (2026-12-22, `car::cabin::bake::albedo_lift`, `cabin_albedo`, `Shade::albedo_lift`): each cabin
texture's area-weighted median face goes to a dark plastic's 0.04 by a power under `ALBEDO_MOST` (from 0.5, light
texels kept, coloured buttons keep their colour), at least 0.01; textures already lighter are left (the quattro's and
Impreza's). The bounce's bake takes the same albedos. `--debug-view cabin-albedo` shows them: every car's cabin median
0.043-0.059, p10 at least 0.01, the Clio's white cage about 0.6. Dash tops (cd/m2) i20 sunny 68 to 240, Yaris overcast
65 to 121, GR Yaris drizzle 10 to 94; day cockpits' pixels at luma 4 or under (01, 02, 04, 21, 22, 23) 45 / 21 / 27 /
27 / 28 / 25 % to 32 / 12 / 17 / 14 / 21 / 11. Then the cabin's range compression came out (it lifted deep shade up
to 1.9x and took a quarter off at the windows): dash tops within +-10 % (the Clio's 22 to 17), shaded faces half a
stop to one darker (roofs 0.1-15, pillars 0.1-210, doors 0.6-890 cd/m2), the same scenes 41 / 17 / 23 / 20 / 24 / 14 %;
night unchanged. Kept: `CABIN_INWARD` (the least a face mirrors of the cabin) and `CABIN_GAMMA` (with the lift, 2.2
would give nearly the same curves). The post's shadow side stands in for the eye's local adaptation until an eye model.

## Colour chart (ours, 2026-12-14)

`viewer --chart camera|up` (`grade_chart.rs`) puts the ColorChecker Classic's 24 patches (X-Rite's sRGB, D65) at their
albedos 3 m ahead at the view's bottom right, lit as the crowd (the lit draws' day light: sun, sky, ground bounce,
shadows), upright to the eye or lying flat (drawn deeper by the slant). A screenshot writes `<png>.chart.json`;
`scripts/grade-chart.py` reads the grey card, white and black, the cast, the contrast (L* per stop from neutral 8 to
3.5; the chart's own 16.7) and the saturation at the same grey (the chart exposed to ours), and leaves out unevenly lit
charts. Outside views only (the in-car view lights lit draws with the cabin's light); the chart is in the meter.

- The tone curve alone (offline, the chart metered to `KEY`): middle grey 106 of 255, the chart's white (+2.3 stops)
  204, white at about +4.4 stops; colour-neutral without the vibrance (lightness-matched dE00 1.1). The vibrance works on
  linear light, where nearly every real colour's saturation is above `VIBRANCE_MAX` 0.35, so it desaturates: chroma x0.90
  at the same grey, orange and yellow x0.80.
- In the engine (8 reference shots' outside views, 7 evenly lit; medians, upright / flat): saturation at the same grey
  x0.83 / x0.89, x0.92 / x0.99 with `VIBRANCE` and `DESATURATE` 0 (a throwaway build), so the vibrance takes about a
  tenth and the light the rest; contrast 11.9 / 13.8 L* per stop either way.
- Open sun (Sipirkakim 52M, day): the grey card 196-204 of 255 (+1.5 stops over the chart's own 122), neutral 8 235-241
  and white 240-245, so the top 1.5 stops share about 10 levels. Overcast and rain: 110-159.
- Golden hour (532, Odry chase): the grey card b* -18 to -28, skin tones turned about 100 degrees toward blue; sun and
  overcast within b* +-3.
- The lit draws and the stage do not take the same light, so the chart's absolute exposure is not the ground's. A
  throwaway clay build (the stage's own-light draws at neutral 5's albedo, the chart beside them): the ground next to
  the flat chart read 0.35 (Sipirkakim 52M), 0.34 (Odry golden) and 0.2 (Sipirkakim rain, soaked) of the chart's
  light, and 2x it on the snowy 10_O, where the chart's white read 117-190 against brighter snow. With the sky's light
  off (`--ambient 0`) Odry's chart and ground were both black (both shaded), so there the lit draws' sky light is about
  3x the stage's: the probe ratio `surroundings` gives (held at least 0.3, toward the open sky) against the computed
  sky the vertex sees; at Sipirkakim the ground beside the chart lay in a shadow the chart a metre above it missed.
  Fixed 2026-12-15 (below): the probe ratio is of display colours and the day's linear light took it as linear.
- Whole frames (chart masked out) go the other way: most of a stage is muted (foliage, gravel, road, below 0.35), so
  the vibrance adds colour there; without it the frames' mid-tone chroma is x0.90 (8 shots, x0.81 to x1.04).
- Against photographs (2026-12-15; 32 Wikimedia Commons photos of rally roads and forest roads by condition,
  `~/rerbr-dev/references/photos` with its manifest; against the 36 outside views of `docs/shots`; whole frame, lower
  60 % alike): shadows (L* 5th percentile 12-14) and highlights (95th, 85-89) match; the mid-tones sit lower (L* median
  39 against 47, 75th 56 against 68) and closer (middle-half spread 29 against 38), which agrees with the chart's
  12-14 L* per stop; mid-tone chroma is x0.6 of the photos' in day, golden hour and fog alike (rain matches), more than
  the chart's x0.83-0.89 under the same light and grade, so the rest is in what the chart leaves out (the stage's
  textures, its lighting path, the haze over distance) and the cameras' own profiles (about x1.1-1.25). The photos'
  EXIF puts clear noon at EV100 12.0-13.6, 1.5-3 stops over sunny 16, so the open sun's grey card at +1.5 stops is a
  camera's exposure, not a fault. Snow is the outlier: the lower frame's median L* 48 against 66, its 95th 67 against
  85, its spread 17 against 41. Caveats: landscapes without cars against chase and flyby views, compact cameras, 13
  photos tagged edited, 3 golden-hour photos.
- Changed after it (2026-12-15; all 49 reference shots before and after, `render-shots.py`; the photos' statistics
  over the 34 outside views on their stages, Gabiria's three left out: the runner drew them on retail `track-10_O`):
  - RSF snow stages by their folder or ground (`Atmosphere::snow_stage`, `skylight::snowy`): Pian del Colle, Peklo and
    Komarov's rows lack the word, so their frames took no snow exposure nor the snow's ground (Komarov chase median L*
    29 to 61, Peklo 42 to 63, Pian 38 to 47); the snow shots' lower frame now median 68 against the photos' 66, 95th 84
    against 85. Converted stages are left out: Monte Carlo's snow flag and snow ground lit Turini's dry hairpin as snow
    (43 to 63), and DiRT Rally's brightness is its own (`sun_stops`, `notes/dirt-rally.md`).
  - `SUN_EXPOSURE` 1.5 to 0.9: sunlit RSF and retail frames +3 to 6 L* at the median (532 chase, Odry, Nordschleife,
    Comb I fog); DiRT Rally's (`sun_stops=0`) unchanged.
  - `post::SATURATION` 1.15 on every frame: the chart at the same grey x0.98 (was x0.89), frames' mid-tone chroma 9.6
    to 11.5 against the photos' 15.8. A pale sky's blue channel reaches 255 sooner: Pirttikulma's cockpit 1.2 to 4.3% of
    the frame with a channel at 250 or more, Pengonpohja 1.0 to 3.7% (with the sun's exposure), others under +1.5%.
  - Tried and dropped: `VIBRANCE` 0.45 with `DESATURATE` 0.1 (+5% chroma, hardly seen); open snow's key (0.9 over the
    land's 0.2, 4.5) with every snow stage taking it (snow frames' median 72 against 50, Vargasen 10% clipped).
- The lit draws and the stage in shade (2026-12-15; clay builds with the light's terms by debug view, 4-6 shots):
  - `surroundings` measures the ambient as cube over open sky in display colours (the probes through `to_display`, the
    sky cube's display colour), and `light_sum` multiplied the day's linear light by it: a forest's 0.1 of the sky lit
    the car and crowd at 0.1^(1/2.2) = 0.35, the clay's 3x. Now linear by day (the game's light keeps it): the grey card
    in shade 100-108 to 74-78 of 255; ground over chart Odry 0.33 to 0.64, 621 0.59 to 1.16, 580 0.77 to 1.44 (the
    band beside it partly sunlit). The 0.3 floor alone at 0.03 changed nothing (the ratios sat above it).
  - The stage's sky multiplied the sky the vertex sees by GTAO, though `combine_ao` means the darker of the two (only
    the crowns' occlusion went into it): Odry's road sees 0.06-0.1 of the sky and took GTAO's 0.1-0.3 near the car on
    top. Now the sky's term takes `combine_ao(min(ambient_occlusion, 1 - v.sky.z), contact)`, the bounce keeps
    `combine_ao(ambient_occlusion, contact)`; Odry's clay ratio 0.33 to 0.42, open ground unchanged.
  - Frames' mid-tone chroma unchanged (x1.00 and x1.01).
- Where the frames' colour goes (2026-12-15, after the changes above): 3 throwaway builds on 4 outside shots, mid-tone
  chroma against main: `ALBEDO_CHROMA_CUT` 0 +3%, `TUFT_SKY_TINT` 1 0%, haze off (`fogged`) +6%; none is the gap. The
  photos' lower 60 %: median mid-tone chroma ours 12.1 against 12.6, the 90th 23.7 against 28.4 (golden 24.0 against
  42.1, 3 photos); L* median 35 against 45, 75th 49 against 59. The gap is in the mid-tones' brightness and the most
  colourful tail, and golden hour's shade: the grey card b* -24 to -31 there (`day_light`'s white balance to the
  open ground's light, partly to a low sun, user's call 2026-11-01).
- The tone curve fitted to the photographs (2026-12-15, user's pick; `post.wgsl` `TONE_*`): Uchimura's full curve
  (contrast `a`, black `c`; at 1 and 1 byte-identical to the filter's), its parameters fitted on a grid to the photos'
  lower-frame L* percentiles (5, 25, 50, 75, 95; rms 1.8-2.1 for the best), three rendered on 6 shots (day, golden,
  rain, snow, DiRT Rally). Lower 60 %, photos / before / mild (+1/3 stop, a 1.1, c 1.2, l 0.2) / fit (+1/2, 1.1, 1.2,
  0.15, taken) / fit with contrast (+1/2, 1.2, 1.2, 0.1): median L* 44.9 / 35.9 / 41.4 / 43.9 / 44.3, 75th 58.8 /
  45.6 / 51.5 / 54.2 / 55.1, 95th 78.4 / 76.6 / 83.1 / 84.6 / 85.2; mid-tone chroma 12.6 / 11.2 / 12.9 / 13.0 / 13.5
  (the gap was the mid-tones' darkness), its 90th 28.4 / 24.0 / 29.1 / 29.6 / 31.0. Sipirkakim's sunny sky paler, its
  pixels with a channel at 250 or more 11 to 19% (clouds and far hills still read); snow 0%, Hafren 1.8 to 1.9%.
  Contrast alone (a 1.15) left the median where it was: it pivots at `TONE_M`, about the frames' median.
- Hue held in the shoulder (2026-12-19, the user's pick 2026-12-19 on the lighting sheet; `viewer --tone hue|channel`, default `hue`,
  `channel` is main's curve on each channel; `post.wgsl` `tone_curve`, `HUE_*`; offline `scripts/tone-sweep.py`,
  `tone-stats.py`): per channel below the curve's knee, above it the colour keeps its input's ICtCp hue and chroma at
  the curve's intensity, held in range by taking chroma off, its strongest channel held to the per-channel curve's.
  - Hue through +3 stops within 1.8 degrees (main: red -20, cyan -25, orange +44 by +5); a red lamp stays red to 8 times
    white and is white by 32 (main: orange by 4); two-channel clipped pixels 1.0-1.9 % to 0.0-0.07 %. HDR output (a
    throwaway build forcing headroom 4, 3 shots): coded values under 0.5, the SDR knee, identical to SDR; the curve
    peaks at the headroom (1.818-1.825 of srgb(4) 1.8247); the shoulder starts at 0.63 of white there, as on main.
  - Cost: post composite 0.16 to 0.25 ms at 1080p, 0.57 to 0.91 ms at 4K (retail 41M start, 120 frames, RX 9060 XT);
    `--tone channel` is main's time. 31 % of that frame's pixels differ by more than 1/255 from `channel`, so the path
    cannot be skipped for the near-grey ones. Tried, no change in time: the grey's PQ on one lane, `exp2`/`log2` for
    `pow`, a saturation gate (0.05); the branch on the strongest channel over the knee already skips the hue path
    below it (the branch alone costs 0.02/0.07 ms, `hue_held` the rest, about 20 `pow`s).
  - Chart (ColorChecker, 3 shots, grey 130-223, `RERBR_EXP`-scaled sweeps): chroma at the same grey over patches whose
    reference is not clipped, main / hue: Sipirkakim x0.77-0.89 / x0.93-0.99, Gabiria x0.83-0.90 / x0.87-0.93, 580
    golden x0.95-0.98 / x1.00-1.11. Lightness-matched dE00 over those patches, Sipirkakim 2.1-3.8 / 1.0-1.4, Gabiria
    5.8-7.5 / 5.9-6.4, 580 golden 5.9-7.2 / 6.5-7.2. Per patch the target "no worse than main" is not met: 22 patch
    readings (of 126 unclipped, 12 charts) are worse by more than 0.3 dE: cyan, magenta, blue flower, bluish green, yellow
    green, purple, worst 580 golden cyan 4.6 to 8.6, Gabiria magenta 5.9 to 8.8. The stage's light is off the chart's
    (blue shade over a warm sun), and main's per-channel rotation toward white happens to offset it; the tone curve
    alone on a neutrally lit chart is worse than main on 10 of 162 patch readings, by at most 1.4 dE.
  - Sky ambient share 1 against 0.5 (experiment, nothing committed; 9 outside views, lower-frame L* medians of
    per-view differences against the hue build at 0.5): share 1 untouched +1.8 +3.1 +3.1 +1.4 -0.4 (5th to 95th);
    `TONE_A` 1.25 +1.2 +2.1 +3.1 +3.3 +1.4; 1.4 +0.5 +2.1 +4.2 +5.1 +2.2; `SUN_EXPOSURE` 1.2 moves only Odry and 532.
    Share 1 lifts shade 1.6-2x (linear p10 +4 to +30 %) and narrows the linear p90/p10 by 0 to 0.8 stops (Odry 4.64 to
    4.08, 532 5.40 to 4.64); the tables' own horizontal sun-over-shade is 4.15 (Odry), 6.39 (532), 3.51 (Sipirkakim),
    against 7.3, 11.8 and 6.0 at share 0.5. No setting holds all five percentiles within 1.5: the best on spread (A 1.25,
    `SUN_EXPOSURE` 0.6) is +1.4 on the spread but +4.2 at the median.

## Open

- Nordschleife (2026-11-10): broad dry-terrain lighting/shadow changes matching the reported symptom are not yet
  isolated. The probe transitions and missing cloud shadows are fixed above; dry diffuse terrain does not read the
  probes, and the sun stays fixed during a drive (`relight::Clock::atmosphere`).
- Sky dome and cloud transforms and inputs (`SkyDome.vso` `c41`-`c66`); stage in-scatter not reproduced.
- Cut-out backdrop strips (Odry's panoramas): a faint light fringe along the ridge, no dark rim (2026-11-25). Their
  edge is a band of partly clear texels with their own colour, the photo's sky (462 `HOR_2`, `Hor_11`: alpha 1-60 at
  level 186-194, the opaque ridge 60-69); the cut at 60/255 falls in it and the black clear texels lie beyond it.
  Tried and dropped (2026-11-25): filling the clear black texels from the kept ones at load and remaking the mips
  (Godot's `fix_alpha_border`; 30-185 ms a stage): backdrops on 462 and 138 about 3 pixels changed per 1080p frame;
  applied to every cut-out (trees, fences), golden-odry and golden-580 RMSE 0.9 % but no difference by eye (the
  re-encode and the upscaler's new input, spread over whole textures), Semetin and 52 none. Clear texels within 2 of an
  edge are black on 0 % of 621's, 532's and 417's cut-outs, 1 % of 176's and 41's, 16-21 % of 580's and Odry's; DXT1
  cut-outs (most of retail's, 38 of 580's 87) are black there by their format and would need DXT5.
  Cut-out textures (2026-11-11, `examples/cutout_survey.rs`, by triangles drawn): most are DXT3 or DXT5 with a
  smooth alpha (7 to 17% of texels neither 0 nor 255); the clear texels are black on 0 to 2% of 621's and 532's,
  10 to 19% of 450's and 580's, 25% of Semetin's, 38 to 53% of Odry's, 25 to 40% of retail 41's and 52's DXT3.
  The stages' DXT1 cut-outs have no clear texels (retail's 15 to 26%, all black).
- Stage `c90`; kind-byte blend bits; reflection items `(1,7)`; water texture.
- Wheel set shown; `Plane_*` shadows; detached node motion; `pc_e_window_*` panels.
