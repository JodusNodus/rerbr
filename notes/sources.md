# Sources (design, 2026-12-03)

Direction (user, 2026-12-03): "everything is just a source of material for us, so they could give us the iso, an rsf
folder, or just individual stages etc." The engine needs no source: physics data, game text, weather rows, AI
field and templates are built in ([standalone.md](standalone.md) "Standalone data layer"), NGP 7.4.778 is a separate
download. A source only adds content: stages, cars, co-driver packs, sound banks, the rally school, pictures. Design
only; nothing here is implemented beyond "Today". Open questions are marked **Q**.

Decisions (user, 2026-12-03), answering the **Q**s below: Q1 an ISO is imported once (only what we use is extracted
into the player folder; the image is not needed after), while an RBR or RSF folder is read in place; Q2 `sources.ini`;
Q3 the player's list order decides duplicates; Q4 the full disc setup (`--install-from-disc`) is retired for the
importer; Q5 several RBR-family sources may be listed together; Q6 the DVD image first. The import brings stages,
car models, the school's data, the retail co-driver voice as a pack and, until our sound replaces it, `audio.dat`;
the disc is read unpatched.

## Source kinds

| Kind | Detected by | Yields | Kept as |
| --- | --- | --- | --- |
| RBR ISO (retail disc image) | ISO 9660 with `data1.hdr` + `data1.cab` (`disc_install::RETAIL`) | retail stages and the school's maps, retail cars, `audio.dat`, HUD bank and stage pictures, spectators/helicopter, ghosts | extract once |
| RBR install (1.0 or 1.02 folder) | `Maps/Tracks.ini` + `misc.rbz` (`install::Folder::read` today; exact checks to define) | as the ISO | reference |
| RSF install | an RBR install with `RX_CONTENT/` / `rallysimfans.ini` | RSF stages (unencrypted), BTB stages in `RX_CONTENT/Tracks`, RSF cars (`Cars/` + `AudioFMOD/` banks), co-driver plugin packs, MyPacenotes; and the RBR content under it | reference |
| BTB stage (folder or zip) | `track.ini` + `objectlist.ini` (`content/kind/btb.rs`) | one stage per folder | extract to `tracks/` (today) |
| Classic stage (RSF-shaped folder, loose `track-N_L.*`, installer) | `content/kind/classic/` | stages | extract to `tracks/` (today) |
| Assetto Corsa track | KN5 + `ai/` (`rbr-ac-tracks`) | one BTB stage per layout | convert into `tracks/` (today) |
| DiRT Rally install | its `locations/` PSSG tree (`rbr-dirt-rally`) | BTB stages per route | convert into `tracks/` (today) |
| Car pack | NGP car pieces (`content/kind/car.rs`, `car_packs`) | cars (physics, model, banks) | extract to `cars/` (today) |
| Co-driver pack | V3 plugin install (`content/kind/codriver.rs`) | call styles, pace notes | extract (today) |
| NGP 7.4.778 | `NGP.dll` + `physics.rbz` (`ngp_install`) | physics for every car | extract to `NGP 7.4.778/` (today) |

Reference vs extract: a big folder the player keeps anyway (RBR, RSF, DiRT install) is read in place and never
written (today's rule, audit 2026-11-03). A zip, ISO or installer is opened once and what we use is written into the
player folder; the download can then go. Conversions (AC, DR) always write: their output is ours, not the source's.
**Q1** ISO: extract only what we use (maps, cars, audio, Generic, SGS/SGA, school; most of the 2.7 GB) or keep the image as a
reference source (no copy, but the image must stay)? Recommend extract, as today's disc setup.

## Library

One file in the player folder, `sources.ini` (**Q2** or a `[sources]` section of `launcher-settings.ini`), one section
per source: kind, path (or "extracted to"), added date, the importer's version, and the last scan's summary (counts,
problems). The catalog keeps each entry's source id (`Origin` today knows Retail / Community / Btb; it becomes the
source id plus the kind of entry). Records, ghosts and favourites stay keyed by map number / car key as now, so
removing and re-adding a source keeps them.

- Rescan: on start, a referenced source is re-listed when its folder's mtime changed (cheap); a manual Rescan per
  source. A missing referenced source lists as unavailable with its entries greyed, not deleted.
- Remove: a referenced source is dropped from the list (its folder untouched); an extracted one asks whether to
  delete its extracted files too.
- Duplicates: the same stage from RBR and RSF (a retail map present in both), or a BTB stage in RSF and in
  `tracks/`. Identity: retail maps by number; community stages by RSF id; BTB by folder name + `track.ini` hash.
  One catalog entry, the first source in the list's order wins, the others shown as "also in". **Q3** list order as
  precedence (drag to reorder) or a fixed order (player folder > RSF > RBR)?
- Precedence where sources disagree: game text never comes from a source (built in, A below). `Cars.ini` slots:
  each car comes with its own entry (pack, RSF car) and only the boot's slot-5 template is built in, so no file wins
  over another. RSF's `TrackSettings` vs RBR's for the same retail map: RSF's (it is the later edit). Stage
  pictures, HUD bank, `audio.dat`: any RBR-family source (identical on every 1.0/1.02/RSF install).

## Game text (done 2026-12-03)

`strings::english` reads only the embedded table (retail 1.0, 1685 keys). The 1.02 patch's `strings.rbz` (RSF's is
byte-equal in this key set) adds `PATCH_MESSAGE`/`PATCH_ERROR`, recases `PC_NEWBUTTON_ESC` and changes `DAN_TEST`;
none of those is shown by the championship, school, pause, retire, HUD or `rbr-school` explain. So no source decides
text.

## What needs which source

- Rally school: an RBR-family source (the school's maps, `ghosts.rbz` demos, school voice in `audio.dat`). None:
  no school (decision 2026-12-01).
- Retail stages and cars: RBR ISO, RBR install or RSF install.
- RSF stages: an RSF install; encrypted stages (`01 a0` headers, `Key` in `[Map]`) are unsupported and listed as such.
- FMOD car sounds: the car's own banks (pack or RSF). Retail voices: `audio.dat` from an RBR-family source; without
  one our fill plays (rejected by ear, to be redone; standalone-plan Direction).
- Nothing: BTB/classic/AC/DR stages, packed cars with models, co-driver packs, NGP.

## Today and the change

Exists: one game folder (`install_folder`, `Paths::game_root`, `RBR_DATA`/`RBR_RSF` point at it), `no_install`
(`<player>/game`, phase 7), the player folder's `tracks/`, `cars/` and co-driver packs, the Add flow (`content/`,
one job per drop), AC and DR imports into `tracks/`, the disc setup (`disc_install`, `--install-from-disc`) that
writes a whole game folder from the ISO plus NGP.

Changes:
1. Settings' "Game folder" becomes a Sources list (add, rescan, remove, order) with the player folder as a fixed
   first row. `install_folder` migrates to one RBR/RSF source; `no_install` becomes "the list has no RBR-family
   source".
2. `Data` takes the RBR-family sources as layers (today install + patch + car root): each retail path resolves in
   list order, then the embedded base. The physics boot still sees one game folder: `<player>/game` holds nothing
   but our templates (phase 7).
3. Catalog scan per source (`Catalog::scan`, `set_community_stages`, `add_tracks_folder`, `set_community_cars`
   already split this way); entries carry their source id; duplicates collapse by identity.
4. The disc setup becomes the ISO importer: extract into `<player>/sources/<name>/` instead of a full game
   folder, no NGP step (NGP is its own source), recorded in the library.
5. The Add flow's results get a source row each (a dropped BTB zip is "extracted from X").

**Q4** keep the full disc setup (a game folder runnable with Wine) as a separate command, or retire it for the
importer? **Q5** should more than one RBR-family source be allowed (RBR + RSF both), or one at a time as today?

## ISO

Releases: PC, Europe 3 Sept 2004 (SCi; Warthog). DVD in the UK, France, Germany, Australia (English, French, German on
one disc); CD-ROM editions in Spain, Italy, Czech Republic, Poland (own language each), Russia (Buka), China. Later
budget re-releases (Sold Out, Mastertronic, ak tronic, a German Ubisoft jewel case). Not sold
digitally. Copy protection: SecuROM 5 (5.03.06 reported) on the standard retail discs, a disc check on the exe only;
the German Ubisoft jewel case reportedly has none. Sources: [Wikipedia](https://en.wikipedia.org/wiki/Richard_Burns_Rally),
[MobyGames](https://www.mobygames.com/game/15389/richard-burns-rally/),
[PCGamingWiki](https://www.pcgamingwiki.com/wiki/Richard_Burns_Rally),
[LFS forum (SecuROM version)](https://www.lfs.net/forum/thread/19107-Drm---),
[Internet Archive redump set](https://archive.org/details/richardburnsrally-pc-redump).

Layout (the English/French/German DVD we have, `docs/install-from-disc.md`): ISO 9660 + Joliet, the installer's
InstallShield cabinets (`data1.hdr`, `data1.cab`, `data2.cab`…; header version 7, raw deflate chunks) holding file
groups (`Root`, `Maps`, `Cars`, ..., the `_` groups are the installer's own). SecuROM changes neither the file system
nor the cabinets: a plain read of the image works (our reader skips the primary descriptor's non-zero reserved
bytes, which libarchive refuses). Read by `rbr_formats::iso9660` and `rbr_formats::installshield` (ported from
[unshield](https://github.com/twogood/unshield), versions 6+); `unshield` itself also reads them. The disc's exe
carries SecuROM and is never used.

1.0 vs 1.02: the official 1.02 patch (`RBR_v102.zip`, 7.95 MB, Oct 2004, an InstallShield 2002 SFX with version-7
cabinets; our `installshield::sfx_files`, `scripts/is_sfx_extract.py`; mirrors:
[PCGamingWiki community](https://community.pcgamingwiki.com/files/file/850-richard-burns-rally-patches-101-102/),
[GameFront](https://www.gamefront.com/games/richard-burns-rally/file/richard-burns-rally-1-02-update-patch),
[SCi support page copy](https://rbr.racesimcentral.net/support.htm)) is whole-file replacement, no binary diffs. Of
the data it replaces (checked against `RBR_DATA`, 2026-12-03): `Scripts.rbz` (one script,
`load_sp_redbull_can1a.lua`), `strings.rbz` (above), 5 car shaders under `PixelShaders/Fog`/`VertexShaders/Fog`
(`CarColorNoDirt`, `CarGlass`, `CarPaint1` `.pso`; `CarPaintInternal`, `CarTexture` `.vso`: the glass shader fix),
and new `audio.ini`, `input.ini`; the rest is exes, DLLs and an SDK plugin. Stages, cars, `audio.dat`, `misc.rbz`
and every other data file are 1.0's. What we read of these: the car shaders (renderer; 1.0's untested in our renderer), the flip scripts (unchanged), `audio.ini` (built-in fallback). So a 1.0 disc is a full content source; the
patch is not needed. Other editions (CD sets, Russian, Chinese) are untested: a CD set splits the cabinets over
discs (`data2.cab` on CD 2), and language editions may name groups or the manual differently.

Plan: (1) the importer reuses `disc_install`'s ISO and cabinet reading and its `RETAIL` checks, writing only the
content groups into `<player>/sources/<name>/` (≈ 0.5 day, mostly moving code); (2) several images for a CD set
(volumes by `data<N>.cab` across the inputs; 0.5-1 day, needs a CD image to test); (3) library row and rescan (with
the Sources list, part of that work); (4) the 1.02 shaders: none needed now; if a renderer path ever needs the
patch's, a hash table of the 5 files picks them from a dropped `RBR_v102.zip` (0.5 day). Effort ≈ 1-2 days after the
Sources list. **Q6** support CD editions now (needs an image) or the DVD only until a player brings one?

No ISO image is in the user's home (`find ~ -maxdepth 5 -iname '*.iso' -size +300M`: none, 2026-12-03); the
listing above is from `original/retail-1.0` and the disc setup's tests.
