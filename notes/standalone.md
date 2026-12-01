# Standalone data audit

Goal: a player needs only ReRBR + their NGP 7.4.778 download + community car packs + community/imported stages
(BTB, Assetto Corsa/DiRT imports); no stock cars, no retail stages. This note measures which retail-install files that
scenario still reads. No replacements, no resolve-order or physics changes.

Method: `RBR_DATA_TRACE=FILE` (`rbr_formats::trace`): `Data::resolve` logs one line per distinct DOS path (layer:
skin/patch/install/install-top/car-root/base/missing) and `rbz::by_name_in` one per distinct archive member (archive,
member, found/missing); unset it costs one environment lookup and changes nothing. Release runs below, `sort -u` per
file. Bypass reads (`data.install().join(...)`, direct `cars::resolve`, index-based archive reads) are listed
statically; the two that fired were confirmed by log lines.

## Decisions (2026-12-01)

- A disc-less setup has no rally school: the school stays available only with a retail install.
- In a disc-less setup, the game folder is ReRBR's own player folder, the one that already holds added stages and
  other content. Its layout is ours to define.

## Standalone data layer (phase 3b: compiled in)

`base/` at the repository root holds only files we author, never game files; paths mirror the game's DOS paths and
archive members are stored as loose files at their member path (e.g. `base/Misc/track_w.ini` for `misc.rbz` →
`Misc/track_w.ini`). The tree is compiled into every binary (`rbr_formats::embedded`, via a build script that
walks `base/` skipping `README.md`); nothing is found at run time, so nothing can go missing, and
`scripts/package.sh` copies nothing. Only small functional game data as generated tables
(`scripts/gen-base-tables.py`; `prime.lsp` stays a Rust table, `rbr_formats::prime_lsp`); assets are never committed.

Lookup order: the skin, the 1.02 patch, the install, the install top and the car root win, in that order, by path;
the embedded base answers last, through the bytes API: `Data::read` for files, `Data::member` for archive members
at the member path. Both trace the answer as `embedded`; `Data::resolve` never returns the embedded files (they
have no path). Retail and patch always win, so nothing changes while an install is present.

`Data::read(dos_path)` serves the bytes callers that used `resolve` + `fs::read` (`Cars/Cars.ini` in the boot, the
car and the sound; the BTB template copy in `rbr_btb::stage::prepare`; `TrackSettings.ini`'s sky sections in
`atmosphere.rs` fall back to the embedded map-41 sections when the `Maps` file is missing).
`Data::member(archive_dos_path, member)` reads a member from its resolved archive when it exists and holds it, else
from the embedded base at the member path; traced like `rbz::by_name_in` (the embedded answer traces as `embedded`).
Onto it moved: `misc.rbz` (`prime.lsp` via `boot::lsp_root`, `times.ini` via `times::read_data`, `nice_w`/`bad_w.ini`,
`track_w.ini`, `particletextures.ini`, `ai.ini`/`aidrv.ini`), `strings.rbz` (`english`), `Scripts.rbz` (`handles.rs`
flip scripts) and `ghosts.rbz` (`school_demo`). Left as they are: NGP's `physics.rbz` reads (`setup.rs`, `catalog.rs`,
`install.rs`, `car_pace.rs`, `boot::lsp_root`'s physics branch), the stage texture archives (index-based reads), and
`Scripts.rbz`'s bulk read in `characters/load.rs` (whole archive plus community overlay) and `LM_Driver.ini` in
`characters/incar.rs` (index scan).

Routed through the bytes API (so the embedded base supplies them disc-less): `Cars/Cars.ini`, `nice_w`/`bad_w.ini`,
`track_w.ini`, `track-41_M.fnc`/`.ini` in `rbr_btb::stage::prepare`, `TrackSettings.ini` (the Add flow
`content/ui.rs:53` still resolves it; `atmosphere.rs` reads the `Maps` file, else the embedded map-41 sections),
`ai.ini`/`aidrv.ini` and `bstrings.eng`. Still `resolve`-only: `Textures/fence.dat` (`fences`),
`Textures/particles.dat` (`sprite_files`; `skidmarks::texture` already was), `Textures/splashalpha.tga` (particles),
`Maps/Tracks.ini` and the `Maps/PS_*.ini` entries (`particle_file`, `btb_particles`, `in_maps`).
Still direct, deliberately: a stage's own files from its `Maps` folder (stage content, not fallback), the RBRHUD gauge
variant (player choice under the RSF root first, `dials`/`rbrhud`), and the NGP DLL (`RBR_NGP_DLL`/game root).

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

## Disc-less run (phase 3b)

The embedded base replaces scratch `RERBR_BASE`: the same scratch folder as 3a but with no retail files at all
(except the `fnc` asset, below) and no `RERBR_BASE`. Verified: pad and BTB `prepare` fail only at
`Maps\track-41_M.fnc: not found` (the `.ini` copies from the embedded minimal file, byte-identical to the prepared
one); with only that retail `fnc` symlinked in, Bareyo and Akina boot and drive 60k steps with the autopilot, the
viewer draws the dry and wet/heavy screenshots (`--at 10`, chase), and `rbr_season::ai::load_ai` loads the embedded
tables (5 mistake rows, 36 tracks; 14 drivers, 7 teams, 8 cars). No CLI path loads a full championship disc-less
(the season examples need retail `Maps`; the launcher's disc-less mode is phase 7).

With the full install the resolved sources are unchanged (retail wins): scenario (a)'s `RBR_DATA_TRACE` is identical
to main's (`Data::read` traces through the same `resolve` lines), and the dry and wet screenshots are byte-identical.
Disc-less screenshots differ slightly (RMSE 0.3-1.0%: no characters, crew, flip spectators or fence cloth, as in
3a); the sky and light are the embedded map-41 sections.

## Disc-less run (phase 3a)

A scratch game folder with no retail files at all (symlinks of read-only sources under `/tmp`): NGP 7.4.778's
`physics.rbz` and `Plugins/NGP.dll`, RSF car 55 (Focus WRC 2006, pack `Ford_Focus_Mk_II_RS_WRC_2006_ngp6`, model
`Cars/FORD_FOCUS_2006/focus06.sgc`, bank `Focus_Mk2_WRC`), BTB Bareyo (`RX_CONTENT/Tracks/Bareyo`, prepared as
`track-1032_M` with `--btb 41`) and the AC import Akina (`AC_akina_uphill`, prepared as `track-1290447_M`).
`RBR_DATA` (and `RBR_RSF`) point at it, `RERBR_HOME` at a scratch player folder, `RERBR_BASE` at a scratch folder holding
temporary retail copies of the B files (deleted at the end); `RBR_PATCH` unset. Tools driven directly (`rbr-standalone
--boot`, `viewer --screenshot`, `rbr-sound`); the launcher's disc-less mode is phase 5 and out of scope.

How far it gets now: pad-tarmac boots (10 steps) and drives 60k steps; Bareyo 1032 boots (10 steps) and drives 60k
steps with the autopilot; Akina 1290447 boots (10 steps); the viewer draws the dry and wet/heavy screenshots
(`--at 10`, chase); `rbr-sound` renders 5 s on pad-tarmac (`--no-codriver`) with the FMOD bank (peak 0.648). The
prepared `track-1032_M.*` (`lbs,dls,mat,trk,col`) are built from the same BTB sources, and the copied `fnc`/`ini`
are byte-identical retail copies, so the stage files match a full install's prepare.

The A list (tolerated, skipped with a log line, no error):

- the retail car shader-file check is removed entirely (`rbr-render/src/car/mod.rs`, `car/files.rs`,
  `bin/viewer/scene.rs`, `tests/car_data.rs`): drawing is our WGSL, the files were only validated. Full-install
  screenshots are byte-identical; the trace loses only the 16 shader resolves.
- `Misc/times.ini` (`rbr-standalone/src/stage.rs`): no reference times, `reference` is `None` (`times: no reference
  times: ...`).
- `Maps/Tracks.ini` (`rbr-render/src/particles/mod.rs:particle_file`): no particle file, no particles (silent when
  no file; BTB tarmac takes none anyway).
- `Root/Scripts.rbz` members (`rbr-standalone/src/handles.rs:objects_before_car`): no flip spectators when the
  scripts are missing (silent); when the scripts resolve (patch) but the spectator models
  (`SGS/mo_spectator_*.sgs`) do not, each script logs `flip spectators skipped: ...` and contributes nothing
  (`interactive handles 0`). The viewer's characters and crew log `characters: not loaded: Scripts.rbz: not found`
  and `crew: not loaded: ...` and draw without them.
- `Textures/fence.dat`, `Textures/particles.dat`, `Textures/splashalpha.tga` and the `Maps/PS_*.ini` particle files:
  fences draw without their cloth textures (per-texture `fences: no texture ...` when the stage has fence lines),
  particles are `None` (see `Tracks.ini`), the splash alpha is `None` (`particles/mod.rs:Drawn::load` catches the
  error and draws nothing).
- `Misc/track_w.ini` (`rbr-render/src/particles/weather.rs:TrackWeather::load`): the defaults (silent).
- `PC_InputFilter.ini` (`rbr-standalone/src/live/start.rs:install_filter_ini`): the built-ins (silent).
- `Cars/GhostCarSettings.ini` (`rbr-render/src/ghost.rs:Look::load`): the defaults (silent).
- The HUD sprite bank (`Generic/PC_Generic_1280.bnk`, `rbr-render/src/stage_picture.rs:Pictures::sprite`): `None` with
  one `stage pictures: ... not found` line (was per-sprite, now once); the HUD logs
  `hud: no pace sprites in the menu bank: the notes are drawn as words` and draws text.
- `Strings/bstrings.eng` (`rbr-formats/src/strings.rs:english`): callers already take `Option` (launcher pages) or
  log and continue (viewer school reasons `school reasons unavailable`, pause/retire/school panels return without
  strings); no change needed.
- `Root/audio.dat` (`rbr-sound/src/data.rs:CarBank::load`): the retail voices are silent (`sound: no Root/audio.dat:
  retail voices silent, FMOD and embedded sounds still play`); the bank keeps our embedded sounds (splashes,
  wet road, grass, brush, branches, thuds, scrape, tarmac skid, glass) with default gains/distances and an empty
  engine, the co-driver empty; the FMOD bank plays the engine. `SchoolBank` is untouched (disc-less has no school).
- The car shadow texture and RBRHUD dials: already silent `None` (no gauges beside the car, the shadow falls back);
  no change needed.

The B list (covered since 3b by the embedded base, except the `fnc` asset; one Rust test per file, gated on
`RBR_DATA`, checks the embedded bytes against the retail file with the code's own parser):

- `Misc/prime.lsp` (**table**, built in: `rbr_formats::prime_lsp`, `scripts/gen-prime-lsp.py`): the 33 scenery
  and 17 car `Solid` names in order, with the `Car` tree rebuilt from them; `boot::lsp_root` reads the retail
  archive, then the built-in.
- `Cars/Cars.ini` (**table**, `rbr-standalone/src/boot/mod.rs:332`): slot 5's section alone
  (`base/Cars/Cars.ini`, `scripts/gen-base-tables.py`); the slot-5 entry's `file_name` (replaced by the pack's model
  via `Data::with_car`) locates the model. Hard error without any layer (`Cars/Cars.ini: not found`).
- `Misc/nice_w.ini` + `Misc/bad_w.ini` (**table**, `Root/misc.rbz` members, `rbr-gameplay/src/weather.rs:142-148`):
  complete, parsed whole (`base/Misc/nice_w.ini`, `base/Misc/bad_w.ini`); a BTB stage (`Season::of_btb`, sky 41) uses
  only the rows of map 41, but all rows are read. Hard error without any layer.
- `Maps/track-41_M.fnc` (**asset**: fence geometry) + `.ini` (**table**: stage settings)
  (`rbr-btb/src/stage.rs:28,61-63`): the `fnc` holds 2 fence groups (24 posts), drawn and physical on a BTB stage as
  under RSF (user decision 2026-11-04), so it is not embedded and `prepare` still needs the retail file
  (`Maps\track-41_M.fnc: not found` disc-less); the `.ini` is never read for a BTB stage (the renderer's
  `[TextureInfo]` read is the classic path), so `base/Maps/track-41_M.ini` is a minimal authored file
  (`NumTextures=0`; the generator fails when retail stops holding 34 `Texture` entries).
- `Maps/TrackSettings.ini` (**table**; `rbr-render/src/atmosphere.rs:Atmosphere::load`): only map 41's 7 `41*` sky
  sections (`base/Maps/TrackSettings.ini`); soft, the defaults when neither the file nor the embedded fallback has
  the sky section (e.g. `41M_crisp_clear`). Interim: phase 6e replaces them with a physical sky.
- `Misc/ai/ai.ini` + `aidrv.ini` (**table**; `Root/misc.rbz` members, `rbr-season/src/ai/mod.rs:26-33`): whole
  (`base/Misc/ai/ai.ini`, `base/Misc/ai/aidrv.ini`; what the championship reads is not clearly separable).
  Hard error when a championship loads them without any layer; not read by a quick-race boot.
- `Strings/bstrings.eng` (**table**; `Root/strings.rbz` member, `rbr-formats/src/strings.rs:46`): whole
  (`base/Strings/bstrings.eng`); the menus and panels read it through `Option`, unchanged.

Still missing for a full disc-less drive: the `fnc` asset (a BTB `prepare` still needs retail
`Maps/track-41_M.fnc`); the launcher's disc-less mode (phase 5); a `rbr-sound --stage` BTB path that passes
`--btb`/`--surface` (it currently treats an override stage number as retail, so BTB sound renders only via pad stages);
fewer than one line per missing flip script (the skip logs once per script, five lines at boot with the patch's scripts).
