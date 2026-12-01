# Standalone data audit

Goal: a player needs only ReRBR + their NGP 7.4.778 download + community car packs + community/imported stages
(BTB, Assetto Corsa/DiRT imports); no stock cars, no retail stages. This note measures which retail-install files that
scenario still reads. No replacements, no resolve-order or physics changes.

Method: `RBR_DATA_TRACE=FILE` (`rbr_formats::trace`): `Data::resolve` logs one line per distinct DOS path (layer:
skin/patch/install/install-top/car-root/missing) and `rbz::by_name_in` one per distinct archive member (archive,
member, found/missing); unset it costs one environment lookup and changes nothing. Release runs below, `sort -u` per
file. Bypass reads (`data.install().join(...)`, direct `cars::resolve`, index-based archive reads) are listed
statically; the two that fired were confirmed by log lines.

## Retail files the scenario reads (unique lines, `sort -u`)

Physics/base config (boot, 17 lines):
`Cars/Cars.ini` (retail slots, `boot/mod.rs:332`); `Root/misc.rbz` → `Misc/prime.lsp` (load list, `boot/mod.rs:341`),
`Misc/times.ini` (records, `times.rs:102`), `Misc/nice_w.ini` + `bad_w.ini` (weather rows, `gameplay/weather.rs:147`),
`Misc/ai/ai.ini` + `aidrv.ini` (championship AI field, `season/ai/mod.rs:27`); `Root/PC_InputFilter.ini` (filter
built-ins, `live/start.rs:284`).

Map 41 stage template: BTB prepare copies `Maps/track-41_M.fnc` + `.ini` (`rbr-btb/src/stage.rs:25-28,61-63`, via
`in_dir`, untraced); the prepared `track-N_M.*` are generated. The sky map's flip scripts come from the patch's
`Scripts.rbz` → `Scripts/montblanc/load_car_flip1..5.lua` (`handles.rs:166-184`); the spectator models they name
(`SGS/mo_spectator_00..03.sgs`, `handles.rs:146-153`).

Rendering (viewer screenshot, 56 lines): the 1.02 patch's car shaders `VertexShaders/Fog/*.vso` +
`PixelShaders/Fog/*.pso` (version-token check, `car/files.rs:110` via `car/mod.rs:527-528`); the characters add their
`.ini`, `_shaders.ini`, `SGS/textures/*.dds`, `SGA/anim_flip_car_*.sga`, `anim_ultra_idle_01.sga`, the rescue
helicopter (`SGS/rescuechopper.*`, `SGA/rescuechopper*.sga`, `characters/load.rs`); `Textures/fence.dat` (fences,
`fences/mod.rs:97`; bypass, confirmed by the `2/2 textures` log line).

HUD/strings: `Root/strings.rbz` → `Strings/bstrings.eng` (`strings.rs:46`, launcher list only);
`Generic/PC_Generic_1280.bnk` + `PC_1280_01.dds` (HUD sprite bank, `stage_picture.rs:137`).

Sound (rbr-sound probe, bank and `--no-fmod` paths): `Root/audio.dat` (SND1 voices, PCN1 co-driver calls,
`rbr-sound/src/data.rs:419`; members are not an rbz) and `audio.ini` from the patch (amps, `data.rs:411`, built-in
fallback); a pack car's `AudioFMOD/<name>.bank` beside it (RSF or player dir, `cars::resolve`, bypass, confirmed by
the `61 slots, 41 recordings` log line).

Gameplay: the above plus `Misc/times.ini`, `ai.ini`/`aidrv.ini`, the flip scripts, `PC_InputFilter.ini`; the
launcher's school page reads `Maps/track-81_M.dls` (`school_page.rs:251`, launcher screenshot only).
`Root/ghosts.rbz` (school demo, `school_demo.rs:33,58`) is not reached by any scenario run.

Counts per group: boot 17 retail lines; screenshot 56 (30 spectator/helicopter, 14 patch shaders, 2 Generic, rest
shared); sound probe 19 system lines (7 more are the probe's retail stage, excluded); launcher 21 (incl. the school
`.dls`). `*_glow` texture probes and the absent `PC_InputFilter.ini` at top/`audio.dat.disabled` variants log
`missing` and read nothing.

## Bypass list (non-test, non-example; install-rooted; untraced)

`Maps` as a folder (stage files found beside the stage or in it): `viewer/scene.rs:258` (stage load),
`particles/mod.rs:214,609` (`.pss`, `.mat` ground), `characters/load.rs:232` (`.lbs`), `characters/mod.rs:191`
(`.dls`), `roadside.rs:420`, `fences/mod.rs:65` (`.fnc`), `dust.rs:159`, `frames.rs:57` (`Cars` scan),
`viewer/main.rs:243` + `standalone/main.rs:175` (pad prepare), `btb.rs:148` (BTB prepare),
`texture-pack.rs:79` (dev tool), `content/ui.rs:53` (`Maps/TrackSettings.ini`, Add flow, not run),
`content/ui.rs:87` (skin-target root). Direct files: `Textures/particles.dat` (`particles/mod.rs:842`, sprites) and
`Textures/splashalpha.tga` (`:616`) fire only with a particle file (BTB tarmac has none); `Maps/Tracks.ini` +
`Maps/PS_*.ini` (`particles/mod.rs:727,737`, same condition; BTB gravel would take `PS_British`);
`Maps/TextureFilenameMap.dat` (`stage/textures.rs:29`, retail/RSF stages only, never here); `Cars/<car>/*.ini` scan
(`particles/mod.rs:814`, same particle condition); RBRHUD `variant` (`dials/mod.rs:423`, `rbrhud.rs:411`, dials on:
RSF root first, then the install); `NGP.dll` via `RBR_NGP_DLL` (`ngp/mod.rs:165-178`, else `resolve`) and the
game-root check (`ngp_dll.rs:41`); BTB archives via untraced helpers (`scene.rs:535,540`, `ksh.rs:73`, `col.rs`,
`file_names` scans); stage textures by archive index (`stage/textures.rs:360-380`, traced with archive and member).

## Scenarios

- (a) RSF 55 Focus WRC (bank `Focus_Mk2_WRC`) on BTB Bareyo 1032 (RX_CONTENT): autopilot boot 60k steps, viewer
  screenshot dry and wet/heavy, added-car pack form 3k steps. `--command` prepared it fresh as `track-1032_M`.
- (b) RSF 49 Lancer Evo II (no bank) on AC import Akina 1290447: boot 60k steps, screenshot.
- Sound/HUD/co-driver/rendering: rbr-sound 60 s on retail Tanner (bank and `--no-fmod` paths; its 7 stage files
  excluded as probe artifacts); HUD Stock overlay drawn in every screenshot; codriver-mod read from RSF
  `Plugins/Pacenote` (community).
- Launcher: `--list`, `--screenshot DIR` (offscreen), `--command` for (a) and (b), all traced.
- Not run: the windowed live drive and replay video (Xvfb has no DRI3, so wgpu gets no presenting adapter; the run
  fails at adapter request after the car select); a rally-school lesson (hence no `ghosts.rbz`).
