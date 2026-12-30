# Sources (2026-12-03: the list, layers and DVD import done)

Direction (user, 2026-12-03): "everything is just a source of material for us, so they could give us the iso, an rsf
folder, or just individual stages etc." The engine needs no source: physics data, game text, weather rows, AI
field and templates are built in ([standalone.md](standalone.md) "Standalone data layer"), NGP 7.4.778 is a separate
download. A source only adds content: stages, cars, co-driver packs, sound banks, the rally school, pictures. What is
built is under "State"; the rest of the note is the design it follows, with the questions (**Q**) the decisions below
answered.

Decisions (user, 2026-12-03), answering the **Q**s below: Q1 an ISO is imported once (only what we use is extracted
into the player folder; the image is not needed after), while an RBR or RSF folder is read in place; Q2 `sources.ini`;
Q3 the player's list order decides duplicates; Q4 the full disc setup (`--install-from-disc`) is retired for the
importer; Q5 several RBR-family sources may be listed together; Q6 the DVD image first. The import brings stages,
car models and the school's data including `audio.dat`. The disc is read unpatched. Decision
(user, 2026-12-03): the retail co-driver voice is dropped (it cannot say every pace note): no pack is imported and the
Sources list offers no retail voice. Only school speech uses `audio.dat` in the game.

## Official content packs

Direction agreed 2026-12-21, hosting and order 2026-12-24. Steps 1 to 3 are built;
[docs/packs.md](../docs/packs.md) defines the packs.

- **Contents.** Our own work only: the Golf and Playground first, then other cars, stages and sounds, each a pack with
  its own version. Converted AC and DiRT stages never; community content stays under "Get more". Provenance and
  redistribution rights are checked per pack.
- **Hosting.** A public GitHub repository, `rerbr-content`. Its git holds the manifests, the licences' texts, the
  catalogue and `publish.py`; the archives are release assets, one release per pack version (`<id>-1.2.0`). GitHub
  allows under 2 GiB per file, with no limit on a release's size or on bandwidth. The catalogue is read as
  committed, from `raw.githubusercontent.com`: not the GitHub API, which limits calls per address, nor GitHub Pages,
  which redirects to the account's own domain. It holds full URLs, so archives can move without a launcher update; only
  its own address is built in. Fallback: Cloudflare R2 (10 GB free, no egress charge). No Git LFS (quotas), no server of our own.
- **Catalogue** (`official/catalogue.rs`). `catalogue.txt`: the Ed25519 signature in hex on the first line, then the
  JSON it signs, `{"packs": [...]}`, each entry the manifest's fields with `url`, `size` and `sha256`. A pack may have
  several versions: a launcher takes the newest it can use, so an old launcher keeps the last one made for it. The
  private key is outside every repository; its public half is `KEYS`, a list, so that a new key can be added a release
  before it is used.
- **Gallery** (`official/gallery.rs`, user 2026-12-24). Our packs are cards with a picture above the community's in Get more
  cars and stages; a card opens the pack's pictures, licence and credits. The pictures are `pictures/<id>/*.jpg` in
  `rerbr-content` (1280x720; `publish.py` alone renews them), listed per pack as `pictures: [{url, sha256}]` under the
  signature, so they change without a new version; the launcher keeps them in `official/.downloads/`. They show only our
  own content.
- **New packs.** `official/.seen.txt` has the ids the player had the chance to see. An id not in it is new: a sidebar card
  with Show and a ×, and New on its card. The first list read starts the record, so nothing is new then.
- **Updates.** Cars and stages alike: a card in the launcher's sidebar with one button for all of them (2026-12-24,
  instead of updating cars in the background). Only installed packs, in versions this launcher can use, never during a
  drive.
- **Times.** The manifest's `driving` counter says which versions compare. Today it only words the notice; times, ghosts
  and replays do not carry it yet.
- **Safety.** The catalogue's signature and each archive's SHA-256 are checked before the install, which already keeps
  the working version on failure. Installed content works offline.
- **No car in git here** (user, 2026-12-24). A car's numbers, sound and model are rerbr-cars'; the checks here drive the
  published Golf (`docs/cars.md` "The checks' car"). 571 MB of rerbr's history was car files on 2026-12-24.

Steps:

1. Done: manifest, `<player>/official/`, the Add's pack kind, `rerbr --pack`, the Golf's and Playground's manifests.
2. Done and published (2026-12-24: the Golf 1.0.0, the Playground 0.41.0): the repository, the signed catalogue, the packs in
   Get more cars and stages with licences and credits, updates, the gallery, the licences' texts in the archives. No
   launcher release reads it yet. Open: `driving` in the times, needed before the first version
   that raises it (times without it count as 1).
   The cars are made in rerbr-cars (2026-12-24), whose `./car pack` hands a finished car to `rerbr-content`.
3. Done (2026-12-24): no built-in cars. The first start's step three (`Page::Pick`, 2026-12-25) shows ours as cards,
   every car and the Playground ticked (user decision), and gvrc.de's cars as a list; what is picked comes in one run,
   with skip and retry; a player from before there were packs (no `official/.seen.txt`) gets the same page once
   (`Page::News`); the copies earlier versions left are version 0 of their packs (`notes/cameras-hud-launcher.md`).
   Open: a full offline download, and packs of the other cars earlier versions had built in.
4. The Spa stages. Before they are published: the credits (SPW, OpenStreetMap, the CC-BY models), and whether Google's
   terms allow what was measured or modelled from Street View (rerbr-tracks' `notes/track-maker.md`).

## State (branch `launcher/sources`, 2026-12-03)

- The list: `<player>/sources.ini`, one `[source]` section each (`kind` rbr/rsf/disc, `path`, `image` for an
  import), in the player's order (`rbr-launcher` `sources/`). The player's folder is the fixed first row, not in the
  file. Every listed source is of the RBR family (RBR install, RSF install, imported DVD). Settings › General shows
  the list (each row: found or not, what it gives first, how many of its stages an earlier source gives, Rescan,
  Remove, move up), Add folder… (refused with the reason without `Cars`/`Maps`) and Import disc image…; the first
  start's page offers the same, the install found in the usual places, and Continue without it. A change writes the
  file and loads the form again. Remove of an imported source asks whether its files go too.
- Migration: a player folder without `sources.ini` takes its list from `install_folder` (one source, kind by
  `rsfdata/`) or `no_install = on` (empty); neither is the first start. The window writes the file at its first
  save; `--list`, `--command`, `--screenshot` never write it. `install_folder`/`no_install` are still written (the
  first source, or `on` for an empty list) for the scripts that read them (`render-shots.py`, `sweep-*.py`).
- "No install" is an empty list: the game folder is `<player>/game` as in phase 7.
- Layers: the first game folder (first present source) is `RBR_DATA`/`--data` and the patch overlay as before;
  the others are `Data::with_layers` in list order, after the install and its `Root\` top, before the car root and
  the embedded base (`rbr_formats::data`, `RBR_DATA_LAYERS`). The launcher passes `RBR_DATA_LAYERS` to the viewer
  only when there are layers; `rbr-standalone` takes `Data::new(--data, RBR_PATCH)` as before (unchanged), so the
  physics boot reads one game folder. A stage or car only a later source has would draw but not boot; every
  RBR-family source holds every retail map, so this does not arise with the kinds listed. `RBR_RSF`/`game_root` is
  the first RSF source (else the game folder): its plugins and RSF cars. `--data`/`RBR_DATA` stands for the whole
  list (no layers).
- Catalog: `Catalog::scan_sources` scans each game folder; a retail map (by number) or car (by key) is listed once,
  from the first, `Catalog::found_in`/`Car::found_in` name all that have it; `set_community_stages` scans every
  game folder's RSF stages (by id) and BTB stages (by folder name) the same way; the player's `tracks/` BTB stage
  that a game folder has too takes that entry's number. Added cars win over RSF's (the player folder is first), RSF's
  copy "also in". The stage browsers' facts and the car inspector show "Also in".
- DVD import (`sources::import`, replacing `disc_install` and `--install-from-disc`, whose NGP step, panel, CLI,
  docs and tests are gone): reads the image (`iso9660`, `installshield`), checks the retail files, refuses a CD set's
  disc (a needed `data<N>.cab` not on it) and copies `Root` (but `.exe`/`.dll` and the retail `physics.rbz`) and the
  groups `Maps`, `Cars`, `Generic`, `SGA`, `SGS`, `Textures`, `PixelShaders`, `VertexShaders`, `sescenes` into
  `<player>/sources/<image name>/` through a temp folder (cancel or failure: the earlier copy stays), then lists it.
  The retail co-driver voice is not imported as a pack (dropped, decision above); `audio.dat` comes for school speech.
  `rerbr --import-disc ISO` does the same from the command line. `--extract-test-data` keeps the same reader.
  `docs/import-disc.md` is the player's doc.
- Verified: unit tests (list round trip and migration; RSF + imported source with a duplicate map, layers,
  `RBR_DATA_LAYERS`; a synthetic DVD image built in the test: import, cancel, re-run, CD refusal); the commands
  golden; `--command` of a migrated RSF home equal to main's but for the program paths and a `--enhance` change
  already on main; `scripts/discless-smoke.sh` PASS (sound skipped: no display); screenshots of the list
  (`/tmp/night/sources/`). A real image (2026-12-03, sha256 `ce494195…75238`, 1 526 583 296 bytes: the European
  1.0 DVD layout, `data1.cab` + a 1.4 GB `data2.cab`, readmes in 7 languages, with a third party's `Crack/` folder
  added, which is not read) imports in 13 min (debug build) to 2.6 GB, 1802 files; every one the reference install
  has is byte-identical. It gives the 36 retail stages (all startable) and the school's maps, `audio.dat` and
  `ghosts.rbz`; its 8 retail cars are not offered under NGP (NGP's `physics.rbz` has no NGP data for them, as with
  any install), so an NGP car pack drives. A pack car on Autiovaara: autopilot boot and screenshot; school lessons
  0, 1, 8, 15 boot and end by the school. Its sound is unverified (no display for the replay drive).
  `imports_the_retail_disc` (`RBR_DISC` + `RBR_DATA`) passes on it.
- Left: item 5 (a source row per Add result: the Add's outputs stay in the player's folder row); mtime rescan on
  start (the list is scanned on every load anyway); CD sets (plan 2); the 1.02 shaders (plan 4); greyed entries of
  a missing source (a missing folder is listed "not found" and gives nothing); RSF cars and plugins from a second RSF
  source.

## Source kinds

| Kind | Detected by | Yields | Kept as |
| --- | --- | --- | --- |
| RBR ISO (retail disc image) | ISO 9660 with `data1.hdr` + `data1.cab` (`sources::import::RETAIL`) | retail stages and the school's maps, retail cars, `audio.dat`, HUD bank and stage pictures, spectators/helicopter, ghosts | extract once |
| RBR install (1.0 or 1.02 folder) | `Maps/Tracks.ini` + `misc.rbz` (`install::Folder::read` today; exact checks to define) | as the ISO | reference |
| RSF install | an RBR install with `RX_CONTENT/` / `rallysimfans.ini` | RSF stages (unencrypted), BTB stages in `RX_CONTENT/Tracks`, RSF cars (`Cars/` + `AudioFMOD/` banks), co-driver plugin packs, MyPacenotes; and the RBR content under it | reference |
| BTB stage (folder or zip) | `track.ini` + `objectlist.ini` (`content/kind/btb.rs`) | one stage per folder | extract to `tracks/` (today) |
| Classic stage (RSF-shaped folder, loose `track-N_L.*`, installer) | `content/kind/classic/` | stages | extract to `tracks/` (today) |
| Assetto Corsa track | KN5 + `ai/` (`rbr-ac-tracks`) | one BTB stage per layout | convert into `tracks/` (today) |
| DiRT Rally install | its `locations/` PSSG tree (`rbr-dirt-rally`) | BTB stages per route | convert into `tracks/` (today) |
| Assetto Corsa Rally install, with its mods | `acr/Content/Paks/` (`rerbr-acr-stages`; mods also from a folder the player names) | one BTB stage per track variant | convert into `tracks/` (today) |
| Car pack | NGP car pieces (`content/kind/car.rs`, `car_packs`) | cars (physics, model, banks) | extract to `cars/` (today) |
| Co-driver pack | V3 plugin install (`content/kind/codriver.rs`) | call styles, pace notes | extract (today) |
| NGP 7.4.778 | `NGP.dll` + `physics.rbz` (`ngp_install`) | physics for every car | extract to `NGP 7.4.778/` (today) |

Reference vs extract: a big folder the player keeps anyway (RBR, RSF, DiRT install) is read in place and never
written (today's rule, audit 2026-11-03). A zip, ISO or installer is opened once and what we use is written into the
player folder; the download can then go. Conversions (AC, ACR, DR) always write: their output is ours, not the source's.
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
- Car sounds come from the embedded set and optional car banks (pack or RSF). See [Gameplay sound](sound.md).
- Nothing: BTB/classic/AC/DR stages, packed cars with models, co-driver packs, NGP.

## Today and the change

Before: one game folder (`install_folder`, `Paths::game_root`, `RBR_DATA`/`RBR_RSF` point at it), `no_install`
(`<player>/game`, phase 7), the player folder's `tracks/`, `cars/` and co-driver packs, the Add flow (`content/`,
one job per drop), AC and DR imports into `tracks/`, the disc setup (`disc_install`, `--install-from-disc`) that
wrote a whole game folder from the ISO plus NGP.

Changes (1-4 done, 5 left; "State" above):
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

Layout (the English/French/German DVD we have, `docs/import-disc.md`): ISO 9660 + Joliet, the installer's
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

Plan ((1) and (3) done, "State"): (1) the importer reuses `disc_install`'s ISO and cabinet reading and its `RETAIL` checks, writing only the
content groups into `<player>/sources/<name>/` (≈ 0.5 day, mostly moving code); (2) several images for a CD set
(volumes by `data<N>.cab` across the inputs; 0.5-1 day, needs a CD image to test); (3) library row and rescan (with
the Sources list, part of that work); (4) the 1.02 shaders: none needed now; if a renderer path ever needs the
patch's, a hash table of the 5 files picks them from a dropped `RBR_v102.zip` (0.5 day). Effort ≈ 1-2 days after the
Sources list. **Q6** support CD editions now (needs an image) or the DVD only until a player brings one?

No ISO image is in the user's home (`find ~ -maxdepth 5 -iname '*.iso' -size +300M`: none, 2026-12-03); the
listing above is from `original/retail-1.0` and the disc setup's tests.
