# Standalone and modern systems: plan

Goal (user, 2026-12-01): a player needs only ReRBR, their NGP 7.4.778 download, community car packs and community or
imported stages; no retail disc. Piece by piece the dependency on the original goes, and an RBR or RSF install
becomes one content source (stages, cars, co-driver packs) beside the BTB, Assetto Corsa and DiRT imports. Engine data
is ours or built in; content comes from sources. Measured dependencies and the base layer: [standalone.md](standalone.md).

Rule: the 1.02 behaviour stays wherever it decides results (physics, timing, damage, the weather's grip rows, gameplay
rules). Presentation tied to old assets is replaced by systems driven by the simulation, not recreated.

## Decisions (user, 2026-12-01)

- Small functional game data (config and number tables, name lists, weather rows, ini settings) may be committed as
  generated tables, with a generator script and a test against the retail file. Assets (textures, sprites, models,
  animations, sounds, speech, binaries) may not.
- `prime.lsp`'s object list is such a table.
- Disc-less, the game folder is ReRBR's own player folder (the one holding added stages); its layout is ours.
- Disc-less, there is no rally school.
- Particles move to a modern system in steps; the 1.02 throwers and `particles.dat` are gone (2026-12-02); the GPU compute system remains.
- The default co-driver is Kokoro's bm_daniel voice (Apache-2.0) rendered by `scripts/codriver-tts/build_pack.py`,
  urgent and through a radio band (user's pick by ear, 2026-12-01); it replaced SentientMattress's CC BY pack (5a).
- Asset licences (user, 2026-12-03): CC0 and CC BY, and also non-commercial (NC, NC-SA) assets, each keeping its own
  licence and credit apart from the code's; ReRBR stays non-commercial while it ships an NC asset. First: the rescue
  helicopter, "Cargas fijas y variables sobre un helicóptero" by Proxecto cREAgal (Sketchfab, CC BY-NC-SA 4.0; our
  converted version under the same licence).
- The retail co-driver voice is dropped (user, 2026-12-03): it cannot say all the pacenotes. The co-driver is the
  built-in pack or a community pack; a call a pack has no take for is skipped and logged once, never filled from
  another voice. The ISO importer does not import the retail speech. Done (2026-12-03): `rbr-sound` reads none of
  it, the launcher offers no retail choice, and settings or command lines that named it get the built-in pack. The
  rally school's instructor is not part of this.

## Direction (user, 2026-12-02)

Fewer fallbacks, better replacements: a presentation system (sound, particles, HUD, sky, co-driver) gets one
replacement better than the original, which then replaces it for everyone, install or not, with no retail branch.
A disc-less-only fallback is a step, not the end state. The original stays the A/B reference in development (paired
renders of the same drive), not a run-time path; the user judges "better" by ear and eye before a retail path is
deleted. Content stays content: a source's stages, car models and FMOD banks are the source's, not defaults. The
1.02 behaviour that decides results stays exact (see the rule above).

Sound by ear (user, 2026-12-02): the synthesised engine (4a), the disc-less tyre/contact (4b) and world/effects
(4c) sets are not good enough ("not good at all"): rejected as replacements. They stay as disc-less-only fill until
redone. Redo: recorded sources only, at full quality (not Freesound's 128 kbit/s previews), the user approving the
sources before anything is built. The engine (user, 2026-12-02): no real-time engine simulation in the game;
default banks rendered offline by an engine-sound generator (engine-sim, DasEtwas/enginesound) as steady-rpm
on-load and off-load loops, played like an FMOD bank (crossfaded by rpm and throttle) for cars without one. The
renders before `989fa44a` drove the car in slow motion on the start line (`rbr-sound` paced one live period per 7 ms
frame); the verdict is re-taken on `/tmp/fair-ab/`.

## Phases

| | Work | State |
| --- | --- | --- |
| 1 | Audit: `RBR_DATA_TRACE`, inventory, bypass list | done |
| 2 | Base layer: `base/`, `Data::member`, bypasses routed, packaging | done (compiled in since 3b: no run-time folder, `RERBR_BASE`/`locate_base` gone) |
| 3a | Disc-less run: optional files skipped when absent, shader-file check removed, `prime.lsp` table, field-level list of what remains | done |
| 3b | Generated tables: `Cars.ini`, `nice_w`/`bad_w.ini`, `track_w.ini`, `times.ini`, `track-41_M.fnc`/`.ini`, `ai.ini`/`aidrv.ini`, `bstrings.eng`; `TrackSettings.ini` retired by 6e | done (3b): install-identical files embedded-only (complete; `RBR_RSF` cross-checked, `track-41_M.fnc` included), install-modified files install-first |
| 4a | Engine sound synthesised from each car's data (cylinders, revs, turbo; `rbr-engine`): research and an offline prototype on 2-3 cars, compared by ear and spectrum with their FMOD banks, then the live mixer. Fixes the 37 RSF cars without a bank (14 installed here) | done: synthesis rejected by ear, redone as default banks from enginesound loops (approved by ear 2026-12-02), again from engine-sim loops (2026-12-23, `notes/sound.md`); every bankless pack or RSF car plays them, install or not, no retail fallback |
| 4b | Tyre, gravel and impact sound from the contact payload (slip, speed, surface, loose depth), layered granular over our CC0 recordings | done (branch `sound/discless-contact` 2026-12-02: all contact fields filled, sources match retail RMS within ~3 dB, with-install renders byte-identical, in-game levels/spectra/events verified disc-less at 14-20 m/s SND1; full-speed camera drives blocked by the re-step body hold, poses frozen but SND1/sound valid) |
| 4c | The rest of `audio.dat` disc-less: wind, ambience, effects | done (2026-12-02): `without_audio_dat` fills every non-contact, non-engine voice (Freesound CC0 + seeded synth, `scripts/make-discless-world.py`, counts and levels as retail); ranged crashes stay silent, engine/tyre/co-driver are other phases'; with-install renders byte-identical |
| 5a | Co-driver: the SentientMattress pack as a normal Pacenote-format pack (`rbr-sound/sounds/codriver/` + `MAPPING.md`), zipped into the launcher and installed like a download on first run; outside-vocabulary calls skipped, default for everyone unless a pack is chosen | done |
| 5b | Co-driver, one complete voice: RBR CoPilot's MIT vocabulary (about 3000 call IDs) as the script; text-to-speech with a shippable voice or a contributed CC0 recording. No mixing voices | done: Kokoro bm_daniel, `build_pack.py` + `calls.tsv`, the built-in pack since 2026-12-01 |
| 6a | Volumetric fog: a froxel volume with the height fog, a lingering dust trail, sun shafts; part of `lighting` | done: the only fog of our lighting (2026-12-02; the opt-in, the launcher switch and the old light shafts' and beams' passes are gone; the retail look removed 2026-12-03) |
| 6b | GPU particles in compute (emit, simulate, sort, draw; depth-buffer collision); the wheel spray moves onto it; `PS_*`, `particletextures.ini`, `particles.dat` retired | step 1 done (built-in particles on the CPU sim: authored pools, spray, rain/snow, skid table + texture); step 2 done: built-in is the only path (2026-12-02: the retail files, `--retail-particles`, `--enhance particles`, `rbr_formats::pss` and the launcher switch removed); step 3 done (2026-12-02): the particles move, sort and draw on the GPU (`particles/compute.rs`; births made on the CPU, collision at the birth's floor height as before; `notes/renderer.md` "GPU particles") |
| 6c | Six-way lit puffs from our own offline bake, motion-vector flipbooks, drawn at half resolution | planned |
| 6d | Wind field (base wind, noise, local vortices) and terrain following for dust | planned |
| 6e | Physical sky and lighting from time of day, the stage's location and the weather's cover, fog and rain, in place of the per-map `TrackSettings.ini` sky sections | step 1 done (branch `render/physical-sky` 2026-12-02): no section is read; the weather row's words (season row, `--sky`) give fog, cover and car light (`Atmosphere::of_words`, retail medians per preset), sun from the bake fit and clock, sky from `skylight`; the embedded table and its generator entry gone; an RSF stage's own section kept as content (its fog and `Comment` time; parent's call 2026-12-02), retail's clear-weather `UseFog` rows dropped (images `/tmp/physical-sky/`); step 2 (branch `render/real-weather`): the medians replaced by cited real-world values (visibilities, oktas, Kasten-Czeplak diffuse and car shadow, wet albedo; rain/snow visibility and thick fog left to the user, `/tmp/real-weather/README.md`) |
| 6f | Small: pace-note symbols as vector icons, the car's blob shadow dropped, fence textures made in code | pace icons (`hud::stock::pace_vector`) and fence stand-ins (`fences::stand_in`) done 2026-12-02; the pace icons are the icons for everyone since, and the fence stand-ins are the fence textures for everyone since (`signs_road` drawn too); the retail A/B paths (`viewer --retail-pace-icons`, `--retail-fences`) and the car's shadow decal (`car_dpshad2.tga`) removed 2026-12-03 (user decision): the menu-bank pace sprites, `fence.dat` and `car_dpshad2.tga` are not read |
| 6g | Disc-less without spectators, flip marshals or the rescue helicopter (no models of our own) | done (3a); the rescue helicopter is ours on every stage since 2026-12-03 (`rbr_render::rescue`), and the crowd, marshals, photographers and flip helpers too (`characters::crowd`, `figures`; Rocketbox, MIT) |
| 7 | RBR as a content source: the install optional in `Data` and the launcher (engine data built in plus NGP; content from a list of sources: RBR, RSF, the player folder, the imports); the launcher's catalog by source; a full disc-less drive in CI | revised first batch: `<player>/game` as game (`rbr_btb::player::GAME`), embedded `fnc`, per-car stand-ins, Welcome two paths, Settings add/clear, empty catalog loads (Start blocked by readiness), one `Settings::no_install()`; verified disc-less: `--list`/`--command`, 60k-step autopilot, viewer dry/wet, `--screenshot` with content + empty, install-set `--command` identical to main; `scripts/discless-smoke.sh` repeats the drive end to end (fresh home, autopilot + screenshot + sound, log scan vs `data/discless-allowlist.txt`); second batch (2026-12-03, [sources.md](sources.md) "State"): the Sources list (`sources.ini`, migrated from `install_folder`), RBR-family sources as `Data` layers in list order, the catalog by source with duplicates "also in", the DVD importer in place of the disc setup; left: a source row per Add result, CD sets |

Order: 3a, then 3b and 5a side by side; 4a's research alongside; 6a to 6d in sequence, 6e after 6a.

## References

- Froxel volumes: Wronski (AC4, SIGGRAPH 2014); Hillaire, "Physically Based and Unified Volumetric Rendering in
  Frostbite" (SIGGRAPH 2015); Kovalovs, "Volumetric Effects of The Last of Us Part II" (SIGGRAPH 2020).
- GPU particles: Thomas, "Compute-Based GPU Particle Systems" (GDC 2014). Wind: Rockenbeck, "Blowing from the West"
  (GDC 2021). Six-way lighting: Unity VFX Graph docs. Half-resolution particles: Cantlay, GPU Gems 3 ch. 23.
- Engine sound: Baldan et al., "Physically informed car engine sound synthesis" (SIVE 2015); engine-sim (MIT).
- Co-driver: freesound.org/people/SentientMattress/sounds/833028 (CC BY 4.0); github.com/HighPriest/RBR_copilot_base
  (MIT, vocabulary only).
