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

Two layers, by who may change the file. Embedded-only, read only from the compiled-in copy, never from disc:
`Misc/prime.lsp` (the existing table; the boot always uses it), `Misc/nice_w.ini`, `bad_w.ini`, `track_w.ini`,
`times.ini`, `Misc/ai/ai.ini`, `aidrv.ini` (all complete), `Strings/bstrings.eng` and
`Maps/track-41_M.fnc` (a BTB `prepare` copies it: 2 fence groups, 24 posts, drawn and physical as under RSF).
`Physics/s_i2003/repair.ini` (2026-12-24; the same file in seven of the eight retail cars) is the service park's
repair tree for a car with none of its own and no NGP archive to read one from (`service::built_in_repair_parts`).
These hash identical between the vanilla retail and the RSF installs; the generator also compares them against
`RBR_RSF` in check mode. Install-first, with the embedded copy as fallback through `Data`'s bytes API:
`Cars/Cars.ini` (`Data::read`) and `track-41_M.ini` (a prepared BTB stage's `.ini` is never read, so `prepare`
always uses our minimal file); RSF modifies `Cars.ini`, so it stays install-first. `bstrings.eng` is retail 1.0's
(1685 keys); the 1.02 patch's `strings.rbz` (RSF's is the same) adds `PATCH_MESSAGE`/`PATCH_ERROR` (its patcher's),
recases `PC_NEWBUTTON_ESC` (`ESCAPE`) and `DAN_TEST`, none of which we show (2026-12-03), so `strings::english`
always reads the embedded copy.

`Data::read(dos_path)` serves the install-first files: the existing layers by path, else the embedded bytes,
traced like `resolve` (outcome `embedded`). `Data::member(archive_dos_path, member)` reads a member from its
resolved archive when it exists and holds it, else from the embedded base at the member path. `Data::resolve`
never returns embedded files (they have no path). Retail and patch win for the install-first files, so nothing
changes while an install is present.

Embedded-only readers take the bytes directly (`rbr_formats::embedded::file`), with no `Data` lookup: the boot's
`prime.lsp` (always the built-in table), `Season::load` (good/bad lists), `TrackWeather::load` (wind),
`times::read_data` (reference times) and `rbr_season::ai::load_ai` (championship field). The Add flow's `content/ui.rs:53` still
resolves the install's `TrackSettings.ini` (import-time: the weather names a stage without its own borrows).
`Data::member` still serves `misc.rbz` (weather's tests), `Scripts.rbz` (`handles.rs` flip scripts) and `ghosts.rbz` (`school_demo`). Left as they are: NGP's `physics.rbz`
reads (`setup.rs`, `catalog.rs`, `install.rs`, `car_pace.rs`), the stage texture archives (index-based reads), and
`Scripts.rbz`'s bulk read in `characters/load.rs` (whole archive plus community overlay). The in-car crew reads
nothing from the install since 2026-12-03 (`LM_Driver.ini` and the crew's figures retired; ours built in).

Install-first through `Data`'s bytes API: `Cars/Cars.ini` (`Data::read`). No longer read (2026-12-03): `Textures/fence.dat`, `Textures/car_dpshad2.tga` and the menu bank's pace sprites (their retail A/B paths removed). The particle files (`PS_*.ini`,
`particles.dat`, `particletextures.ini`, `splashalpha.tga`, `Tracks.ini`'s particle entry) are no longer read at all.
Still direct, deliberately: a stage's own files from its `Maps` folder (stage content, not fallback), the RBRHUD gauge
variant (player choice under the RSF root first, `dials`/`rbrhud`), and the NGP DLL (`RBR_NGP_DLL`/game root).

## Retail files the scenario reads (unique lines, `sort -u`)

Physics/base config (boot, 17 lines):
`Cars/Cars.ini` (retail slots, `boot/mod.rs:332`); `Root/misc.rbz` → `Misc/prime.lsp` (load list, `boot/mod.rs:341`),
`Misc/times.ini` (records, `times.rs:102`), `Misc/nice_w.ini` + `bad_w.ini` (weather rows, `gameplay/weather.rs:147`),
`Misc/ai/ai.ini` + `aidrv.ini` (championship AI field, `season/ai/mod.rs:27`). `PC_InputFilter.ini` is no longer
read (2026-12-02: the built-in grid always).

Map 41 stage template: BTB prepare copies the embedded `Maps/track-41_M.fnc` + `.ini`
(`rbr-btb/src/stage.rs`, no `Data` lookup); the prepared `track-N_M.*` are generated. The sky map's flip scripts come from the patch's
`Scripts.rbz` → `Scripts/montblanc/load_car_flip1..5.lua` (`handles.rs:166-184`); the spectator models they name
(`SGS/mo_spectator_00..03.sgs`, `handles.rs:146-153`).

Rendering (viewer screenshot, 56 lines): the 1.02 patch's car shaders `VertexShaders/Fog/*.vso` +
`PixelShaders/Fog/*.pso` (version-token check, `car/files.rs:110` via `car/mod.rs:527-528`); the characters add their
`.ini`, `_shaders.ini`, `SGS/textures/*.dds` and `.sga` clips for the animals and birds only (the rescue
helicopter is ours since 2026-12-03, built in: no `rescuechopper.*` read; the people too, the crowd and the recovery's
crew built in: no spectator, media or marshal model, `anim_flip_car_*` or set-piece clip read, 108 fewer unique lines
on track-34_E, none added). The fences draw ours, made in code.

HUD/strings: `Root/strings.rbz` → `Strings/bstrings.eng` (`strings.rs:46`, launcher list only);
`Generic/PC_Generic_1280.bnk` + `PC_1280_01.dds` (HUD sprite bank, `stage_picture.rs:137`).

Sound (rbr-sound probe, bank and `--no-fmod` paths): `Root/audio.dat` (SND1 voices, PCN1 co-driver calls,
`rbr-sound/src/data.rs:419`; members are not an rbz) and `audio.ini` from the patch (amps, `data.rs:411`, built-in
fallback); a pack car's `AudioFMOD/<name>.bank` beside it (RSF or player dir, `cars::resolve`, bypass, confirmed by
the `61 slots, 41 recordings` log line).

Gameplay: the above plus `Misc/times.ini`, `ai.ini`/`aidrv.ini`, the flip scripts; the
launcher's school page reads `Maps/track-81_M.dls` (`school_page.rs:251`, launcher screenshot only).
`Root/ghosts.rbz` (school demo, `school_demo.rs:33,58`) is not reached by any scenario run.

Counts per group: boot 17 retail lines; screenshot 56 (30 spectator/helicopter before the helicopter was ours, 2026-12-03; 14 patch shaders, 2 Generic, rest
shared); sound probe 19 system lines (7 more are the probe's retail stage, excluded); launcher 21 (incl. the school
`.dls`). `*_glow` texture probes and the absent `PC_InputFilter.ini` at top/`audio.dat.disabled` variants log
`missing` and read nothing.

## Bypass list (non-test, non-example; install-rooted; untraced)

`Maps` as a folder (stage files found beside the stage or in it): `viewer/scene.rs:258` (stage load),
`particles/mod.rs` (`.mat` ground), `characters/load.rs:232` (`.lbs`), `characters/mod.rs:191`
(`.dls`), `roadside.rs:420`, `fences/mod.rs:65` (`.fnc`), `dust.rs:159`, `frames.rs:57` (`Cars` scan),
`viewer/main.rs:243` + `standalone/main.rs:175` (pad prepare), `btb.rs:148` (BTB prepare),
`texture-pack.rs:79` (dev tool), `content/ui.rs:53` (`Maps/TrackSettings.ini`, Add flow, not run),
`content/ui.rs:87` (skin-target root). Direct files: `Maps/TextureFilenameMap.dat` (`stage/textures.rs:29`, retail/RSF stages only, never here); RBRHUD `variant` (`dials/mod.rs:423`, `rbrhud.rs:411`, dials on:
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
and no `RERBR_BASE`. Embedded-only files are never read from disc. Verified: pad and BTB `prepare` succeed
disc-less (both the `.fnc` and the `.ini` come from the embedded base); Bareyo and Akina boot and drive 60k steps
with the autopilot
(reference times present, fence posts 24), the viewer draws the dry and wet/heavy screenshots (`--at 10`, chase),
and `rbr_season::ai::load_ai` loads the embedded tables with no arguments (5 mistake rows, 36 tracks; 14 drivers,
7 teams, 8 cars). No CLI path loads a full championship disc-less (the season examples need retail `Maps`; the
launcher's disc-less mode is phase 7). Disc-less audit 2026-12-02 (Bareyo/Pirttikulma/Kaihuavaara, chase + cockpit,
day + night + rain): the BTB `sky 41M_crisp_clear` blob grid is the author's dome, byte-near-identical with the
install (sky-region RMSE 0.26, 0 px > 8) — not a disc-less gap; the `.fnc` tape/post stand-ins draw in place
(pixel-near-identical to retail by design); cockpit shows no crew (empty wheel, no panic); night headlights,
rain/snow, wipers and wet-road reflections all draw.

With the full install the install-first sources are unchanged (retail wins): scenario (a)'s `RBR_DATA_TRACE` differs
from main's only in the five removed `member ... found` lines (`Misc/prime.lsp`, `nice_w.ini`, `bad_w.ini`,
`track_w.ini`, `Misc/times.ini` are never read from disc now); `ai.ini`/`aidrv.ini` leave no lines either way
(no quick-race read). The dry and wet screenshots are byte-identical. Disc-less screenshots differ slightly
(RMSE 0.3-1.0%: no characters, crew, flip spectators or fence cloth, as in 3a; since 2026-12-03 our crowd and
recovery crew draw disc-less, built in); the sky and light come from the
embedded complete sky file.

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
- `Root/Scripts.rbz` members (`rbr-standalone/src/handles.rs:objects_before_car`): no flip spectators when the
  scripts are missing (silent); when the scripts resolve (patch) but the spectator models
  (`SGS/mo_spectator_*.sgs`) do not, each script logs `flip spectators skipped: ...` and contributes nothing
  (`interactive handles 0`). The viewer's characters log `characters: not loaded: Scripts.rbz: not found`
  and draw without them; our crowd, recovery crew and in-car crew (built in) draw either way.
- `Textures/fence.dat`: not read (2026-12-03); the fences always draw our textures made in code
  (`fences/mod.rs:stand_in`). The particles are built in (`particles/builtin.rs`), so no file is missing for them.
- `Cars/GhostCarSettings.ini`: no longer read (2026-12-02); `ghost::Look::default` holds its three values (ambient
  0.5 0.5 0.7, fade 100, opacity 0.7), so a full install draws the same ghost.
- The HUD sprite bank (`Generic/PC_Generic_1280.bnk`, `rbr-render/src/stage_picture.rs:Pictures::sprite`): `None` with
  one `stage pictures: ... not found` line (was per-sprite, now once). The HUD reads no sprite from it: the pace notes
  are our vector icons (`hud::stock::pace_vector`; text calls still words). The stage picture stays `None` disc-less: the loading screen shows the title and bar without one
  and the launcher falls back to the driveline outline, so nothing visible is wrong and no placeholder was added.
- `Strings/bstrings.eng` (`rbr-formats/src/strings.rs:english`): always the embedded table; nothing to miss.
- `Root/audio.dat` (`rbr-sound/src/data.rs:CarBank::load`): the retail voices are silent (`sound: no Root/audio.dat:
  retail voices silent, FMOD and embedded sounds still play`); the bank keeps our embedded sounds (splashes,
  wet road, grass, brush, branches, thuds, scrape, tarmac skid, glass) with default gains/distances and an empty
  engine, the co-driver empty; the FMOD bank plays the engine. `SchoolBank` is untouched (disc-less has no school).
- The car shadow texture (`Textures/car_dpshad2.tga`): not read (its decal removed 2026-12-03; our contact shadow
  always). The cloud faces (`Maps/Clouds.lbs`, `Maps/Clouds.ini`, `Maps/Clouds_textures.rbz`) and the stages'
  baked shadow light maps (`ShadowTexture`, `track-*_textures/shadow_*.dat`): not read (the retail look removed
  2026-12-03; our sky, clouds and sun shadows stand in). RBRHUD dials are the car pack's content, not retail.

The B list (embedded-only complete since 3b unless noted; one Rust test per file, gated on
`RBR_DATA`, checks the embedded bytes against the retail file with the code's own parser):

- `Misc/prime.lsp` (**table**, built in: `rbr_formats::prime_lsp`, `scripts/gen-prime-lsp.py`): the 33 scenery
  and 17 car `Solid` names in order, with the `Car` tree rebuilt from them; the boot always uses the built-in table
  (the retail read is gone; `rbr-formats/tests/prime_lsp.rs` pins equality).
- `Cars/Cars.ini` (**table**, `rbr-standalone/src/boot/mod.rs:332`): slot 5's section alone
  (`base/Cars/Cars.ini`, `scripts/gen-base-tables.py`); the slot-5 entry's `file_name` (replaced by the pack's model
  via `Data::with_car`) locates the model. Hard error without any layer (`Cars/Cars.ini: not found`).
- `Misc/nice_w.ini` + `Misc/bad_w.ini` (**table**, embedded-only complete): parsed whole by `Season::load` (no
  `Data` lookup); a BTB stage (`Season::of_btb`, sky 41) uses only the rows of map 41, but all rows are read.
- `Misc/track_w.ini` (**table**, embedded-only complete): `TrackWeather::load` parses map 41's section from it
  (no `Data` lookup, no missing path); a BTB stage's wind is map 41's.
- `Misc/times.ini` (**table**, embedded-only complete): `times::read_data` parses it with no `Data` lookup, so
  reference times exist disc-less (the 3a missing-file tolerance is gone).
- `Maps/track-41_M.fnc` (**table**, embedded-only complete) + `.ini` (**table**: stage settings)
  (`rbr-btb/src/stage.rs`): the `fnc` holds 2 fence groups (24 posts), drawn and physical on a BTB stage as
  under RSF (user decision 2026-11-04); `prepare` copies the embedded bytes with no `Data` lookup. The `.ini` is
  never read for a BTB stage, so `prepare` always uses the minimal authored file (`base/Maps/track-41_M.ini`:
  `NumTextures=0`; the generator fails when retail stops holding 34 `Texture` entries).
- `Maps/TrackSettings.ini` (**gone** as a table, phase 6e 2026-12-02): the sky values are ours from the weather row's
  words (`Atmosphere::of_words`), no embedded table. A retail stage's section gives only its `SunDir` from the install
  (`with_retail_sun`, used where the bake fit is weak); disc-less there are no retail stages. A RallySimFans stage's `TrackSettings<id>.ini` is read
  for its section names (the season's rows, `Season::of_rsf`: result-deciding, kept) and the chosen row's fog and
  `Comment` (the author's content, `rsf::settings_section`) only.
- `Misc/ai/ai.ini` + `aidrv.ini` (**table**, embedded-only complete): `rbr_season::ai::load_ai` parses them with
  no `Data` lookup (not read by a quick-race boot).
- `Strings/bstrings.eng` (**table**; embedded-only whole): `rbr_formats::strings::english` reads the embedded copy
  only; the 1.02/RSF table differs in no key we show.

Still missing for a full disc-less drive: nothing in our look beyond the A list. `rbr-sound --btb/--surface --stage` renders a converted stage (its siren spheres from its
own `.dls`); the flip-script skip logs one line per boot. The launcher's Add flow no longer reads the install's
`TrackSettings.ini`: a classic stage without weathers gets the rows of its surface kind (`write::BORROWED`, names
only; the sky comes from the words, `Atmosphere::of_words`).

## No-install launcher (phase 7, first batch, revised)

With no install set (an empty Sources list, `sources.ini`; before the list `no_install = on` with an empty
`install_folder`, which migrates to it: [sources.md](sources.md)) the game folder is a
dedicated, otherwise-empty folder inside the player folder (`<player folder>/game`,
`rbr_btb::player::GAME`, created if missing): `Data::new(<player>/game, None)`, `RBR_DATA`/`RBR_RSF` point at
it, so `Cars\Cars.ini` etc. can never collide with the player's own `cars/`/`tracks/`. The form loads with an
empty catalog too (no maps, no cars): Start stays blocked by the readiness reasons (`no stage`/`no car`/NGP),
and the Drive/Circuit/Capture pages draw their empty states instead of indexing the catalog. Verified disc-less
(scratch `RERBR_HOME`, no `RBR_DATA`/`RBR_RSF`/`RBR_PATCH`): `rerbr --list` shows the added car and the BTB stage;
`rerbr --command` succeeds (`RBR_DATA`/`RBR_RSF` = `<player>/game`); the 60k-step autopilot boots and drives
(`rbr-standalone --boot`, NGP from the kept folder); the viewer screenshots dry and wet; `rerbr --screenshot`
draws the main pages with content and the empty state (fresh home, no content); with the install set `rerbr
--command` is byte-identical to main (BTB + retail, ignoring the replay timestamp and binary paths).
`Catalog::scan` lists no retail slots and keeps added cars per car, a model-less one unavailable with `needs the
RBR install (no model of its own)`; Welcome offers `Continue without it`, Settings adds the install back or clears
to no install, and the NGP download works with no install. Skipped: retail cars and stages (none listed), the
rally school (no retail maps), and model-less added cars (listed, not drivable). `scripts/discless-smoke.sh`
repeats this end to end on a fresh home (launcher commands, autopilot, screenshot, sound, log scan).
