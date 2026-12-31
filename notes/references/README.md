# External references

What third parties gave this repository, under which licence, and what it is used for. A fact taken from a reference is checked
against the original's code before anything rests on it, and the code names the reference.

Assets carry their own lists: `crates/rbr-sound/sounds/CREDITS.md` (every recording, voice and sampled engine),
`crates/rbr-sound/data/fsb-vorbis/README.md`, and `CREDITS.md` in `crates/rbr-render/assets/`'s `crew`, `crowd`, `helicopter` and
`relief`. The InstallShield reader (`crates/rbr-formats/src/installshield.rs`) is ported from unshield
(https://github.com/twogood/unshield, MIT, Copyright (c) 2003 David Eriksson).

## Copied

| Reference | Files | Licence | Useful for |
|---|---|---|---|
| NGPCarMenu by MIKA-N, https://github.com/mika-n/NGPCarMenu (src/RBRAPI.h) | `ngpcarmenu/RBRAPI.h`, `ngpcarmenu/LicenseText.txt` | MIT-style plus: derived work must be published as open source (the owner accepted this on 2026-10-14). Keep the copyright notice with anything copied or derived from it. | Next-stage settings 0x01660800 (track, car, tyre 0-6, weather 0-2, damage 0-3 at +0x50), car object 0x008EF660 (+0x100 quat, +0x110 matrix, +0x190 spin, +0x1C0 velocity, +0x85C controls), game-mode state machine 0x007EAC48+0x728, race/HUD state 0x0165FC68, pace notes, menu system. |
| Hash without Sine by David Hoskins, https://www.shadertoy.com/view/4djSRW (`hash13`, `hash32`) | `hash`, `landing_hash` in `crates/rbr-render/src/shader.wgsl`, `soft_hash` in `crates/rbr-render/src/particles/particles.wgsl`; `hash-without-sine/LicenseText.txt` | MIT. Keep the copyright notice with the functions. | Shader hashes that every GPU computes alike. |
| GT7 tone mapping by Polyphony Digital (SIGGRAPH 2025 Physically Based Shading course), https://blog.selfshadow.com/publications/s2025-shading-course/pdi/supplemental/gt7_tone_mapping.cpp | The ICtCp conversion and the hue held in the shoulder (`GT7_*`, `HUE_*`, `TO_LMS`) in `crates/rbr-render/src/post.wgsl`; `gt7-tone-mapping/LicenseText.txt` | MIT. Keep the copyright notice with anything copied from it. | The post pass keeps a bright colour's hue. |
| FableFlight by Rolandjg, https://github.com/FableFlightTeam/FableFlight (`src/shaders/clouds.wgsl`: `cloud_phase`, `cloud_glow`) | `volume_sun` and `VOLUME_PEAK`, `VOLUME_GLOW`, `VOLUME_SILVER` in `crates/rbr-render/src/cloud_volume.wgsl`; `fableflight/LicenseText.txt` | MIT. Keep the copyright notice with anything copied from it. | The clouds' light toward the sun: diffraction peak, glow through the body, silver lining. |
| Natural Mod Filter 42.1 by ears1991 (Assetto Corsa post-processing filter, RaceDepartment), `pure_scripts/Natural_Mod.lua` (Pure custom tone map; Uchimura 2017's curve) | `tone_curve`, `uchimura` and the `TONE_*`, `VIBRANCE*`, `DESATURATE` values in `crates/rbr-render/src/post.wgsl` | None stated (readme only). Used as is: the owner accepted the risk on 2026-11-21. | The post pass's tone curve and vibrance. |
| Geist and Geist Mono 1.9.2, https://github.com/vercel/geist-font | Geist Regular, Medium, SemiBold and Geist Mono Regular, Medium as static TTFs in `crates/rbr-render/assets/fonts/`, with `OFL.txt` | SIL OFL 1.1 | The fonts of the launcher, the HUD and the menus (`fonts.rs`). |

NGPCarMenu's licence also credits: Suxin's replay entry point notes (https://suxin.space/notes/rbr-play-replay/) and
TheIronWolf's RBR pace-note interface (https://gitlab.com/TheIronWolfModding/rbrcrewchief).

Git's history also holds these Freesound recordings, which nothing in the tree uses:
[EverydaySounds, VW Golf GTI Water Skid](https://freesound.org/people/EverydaySounds/sounds/268625/),
[Breviceps, Passing Car (Wet road)](https://freesound.org/people/Breviceps/sounds/462862/),
[domenicodr, Car wipers](https://freesound.org/people/domenicodr/sounds/607129/),
[Mirandat7, agua contra el auto](https://freesound.org/people/Mirandat7/sounds/614993/),
[kyles, foliage leaves rustle brush movement](https://freesound.org/people/kyles/sounds/637547/),
[worthahep88, Hitting Tall Grass](https://freesound.org/people/worthahep88/sounds/319208/) and
[Talll Grass Hits 2](https://freesound.org/people/worthahep88/sounds/319215/) (all CC0 1.0), and
[timgormly, Metal Tool Drag1](https://freesound.org/people/timgormly/sounds/170962/) (CC BY 4.0).

## Cited, not copied

Facts read from these projects and written in our own words. No code of theirs is here; some are GPL-3.0, so keep it that way.

| Reference | Licence | Useful for |
|---|---|---|
| RBR track exporter for Blender, https://github.com/RichardBurnsRally/blender-track-exporter. The source is only in the release zips (`releases/rbr-track-exporter-v0.3.2.zip`, package `rbr_track_formats/`). | GPL-3.0 | Writer-side models for `.trk`, `.col`, `.mat`, `.fnc`, `.dls` and `.lbs`, plus the material id list; names for all vertex and pixel shader IDs, the vertex attributes of each geometry type, object-lane sway data and LOD/alpha modes, render-state flags. It covers only what the exporter writes, so it does not show every retail variant. |
| Ego Engine Modding by Petar Tasev, https://github.com/EgoEngineModding/Ego-Engine-Modding (`src/EgoEngineLibrary`: `Graphics/Pssg`, `Xml/XmlFile.cs`, `Archive/Jpk`, `Formats/TrackQuadTree`) | MIT (`LICENSE`). Keep its notice with anything ever copied from it. | Layouts of DiRT Rally's PSSG scenes, binary XML, JPAK containers and collision quadtree cells, confirmed on the install (`crates/rbr-dirt-rally`). |
| ego.nefsedit by Victor Bush (`VictorBush.Ego.NefsLib`) | MIT | The NeFS 2.0 archives of DiRT Rally 2.0 and where its executable keeps the headers of the headless ones (`nefs.rs`, `exe.rs` in `crates/rbr-dirt-rally`). |
| acr-extrastages (cherrymcgerry), https://github.com/cherrymcgerry/acr-extrastages (sections 1, 3.5 and 3.6 of its page on DiRT Rally 2.0's formats; `surface-map.toml`) | Apache-2.0 | Read for facts only, no code taken: the headless `game*.dat` archives and their lookup order (`game_2_1.dat`, `game_2.dat`, location, `game_1.dat`, `game.dat`), `surface_materials.xml` and its `base_name` inheritance, the `language_eng.lng` keys (`crates/rbr-dirt-rally`). |
| RBRHshift 3.5 (Racer_S, mod by Menkaura81), https://github.com/Menkaura81/RBRHshift3.5 (`src/shifter.h`) | GPL-3.0 | Car object `0x008EF660`: f32 clutch at `+0x86C` (bite point compared against 0..1) and writable gear at `+0x1100` (0 reverse, 1 neutral, 2-7 gears 1-6). Writing it changes gear. It writes only while the long at `0x0165F10F` is nonzero (meaning still unknown). Not checked in our code. |
| RBRControls 5.3.7.0 HShifter (Steven Lee, mika-n, Towerbrah, Detegr, RSWats), from the RSF install; no public source, read from the DLL | MIT (stated in the DLL folder) | The realistic H-shifter's first model. |
| crossover-ffb (0xbiel), https://github.com/0xbiel/crossover-ffb (`Sources/WheelCore/EffectEngine.swift` `LogitechWheelCommand.leds`) | MIT | Logitech's classic rev LED command, `f8 12 <mask>` (bits 0-4 the LEDs) in the 7-byte output report of the G29 and G923 PS, which `rbr_input::wheel_lights` sends off Linux. |
| rbr-setup-extractor, https://github.com/wbsth/rbr-setup-extractor | none stated | Replays (`.rpl`) hold the car setup as plain `.lsp` text, from `(("` to `)\n ))`. |
| openRBRVR, https://github.com/Detegr/openRBRVR (`src/RBR.cpp`, `src/Dx.cpp`) | MPL-2.0 | VR renderer for 1.02 on DXVK. Exe render function `0x47E1E0`, camera functions `0x487680` (change camera), `0x4825B0` (camera position), `0x4BF690` (field of view), `0x485760` (bumper cam), particle renderers `0x5EFF60`/`0x5EFED0`/`0x5EFFD0`/`0x5ECA60`; the game creates 40 vertex shaders; vertex shader constants c0 (world-view-projection) and c20 (the matrix its sky and fog patch rewrites). The disassembly confirms the two registers; the other addresses are not checked in our code. |
| AMD FidelityFX SDK SSSR, https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK (`sdk/include/FidelityFX/gpu/sssr`), and DiligentFX's write-up of its port, https://github.com/DiligentGraphics/DiligentFX/tree/master/PostProcess/ScreenSpaceReflection; Heitz 2018, "Sampling the GGX Distribution of Visible Normals" | MIT; Apache-2.0 | The screen-space reflections' depth pyramid and hierarchical march, and their GGX rays (`ssr.wgsl`, `depth_pyramid.wgsl`). |

Checked and not useful: pmfrlyn/RBRTools (setup diff plus RSF/NGP UDP telemetry, not 1.02) and
tobier/rbrpad (rumble via SimHub and NGP telemetry).
