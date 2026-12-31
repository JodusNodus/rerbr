# Sources: where the game's files come from

ReRBR runs without any RBR install. What the engine needs is built in, NGP 7.4.778 is a download of its own, and stages,
cars, co-driver packs and sounds come from sources the player adds. An RBR install is one of them.

## The sources list

`<player>/sources.ini` lists the game folders in the player's order, one `[source]` section each: `kind` (`rbr`, `rsf` or
`disc`), `path`, and `image` for an imported disc. The player's own folder comes before them all and is not in the file.
Code: `rbr-launcher/src/sources`.

- A game folder has `Maps` and `Cars`. One with `rsfdata/` is a RallySimFans install.
- Installs are read in place and never written. What the player adds is copied into their own folder.
- The order decides duplicates: a stage or car is listed once, from the first source that has it, and "also in" the others. The
  same are retail maps of one number, RallySimFans' stages of one id, BTB stages of one folder name and cars of one key.
- The first game folder is `RBR_DATA`. The others are layers under it (`RBR_DATA_LAYERS`), which only the viewer gets: the
  physics boots from one game folder. This holds because every install and disc has every retail map.
- The first RallySimFans source is `RBR_RSF`: its plugins and cars.
- An empty list is a setup without an install. Its game folder is `<player>/game`, which stays empty, so that no game path
  meets the player's own `cars/` and `tracks/`.
- `install_folder` and `no_install` in the settings file follow the list, for the scripts that read them.

The order in which one file is looked up is in `rbr_formats::data`. `RBR_DATA_TRACE=FILE` writes every path a run asks for
and the layer that answered.

## What is built in

| What | Where | From an install? |
| --- | --- | --- |
| Weather rows, wind, reference times, the championship's drivers, English game text, map 41's fences for BTB stages | `base/`, compiled in (`rbr_formats::embedded`) | Never: every install has the same |
| The service park's repair tree, for a car with none and no NGP archive | `base/` | Never |
| `Cars.ini`'s slot 5, which every pack car takes | `base/` | First: RallySimFans changes the file |
| `prime.lsp`'s object list | `rbr_formats::prime_lsp` | Never |
| The 1.02 program's data words | `rbr_formats::exe_data` | Never |
| The 1.02 patch's sound levels (its `audio.ini`) and its one script change | `rbr-sound`'s constants, `rbr_formats::scripts` | Never |
| Driving and menu sounds, the co-driver, crowd, marshals, crew, helicopter, fences, particles, sky | `crates/*/assets` and the code | Never |

`base/README.md` has the rules for a new file, `scripts/gen-base-tables.py` writes them, and a test compares each with the
retail file.

## What an install still gives

- The stages' own files (`Maps`), their texture archives and `Maps/TextureFilenameMap.dat`, and a retail stage's sun
  direction (`Maps/TrackSettings.ini`). A RallySimFans stage's `TrackSettings<id>.ini` gives its weathers, its sun direction and
  the time of day its author states.
- The retail cars' models. NGP's own `physics.rbz` has no data for these cars, so under NGP they only stand in for a pack car
  without a model.
- The animals and birds (`Root/Scripts.rbz`, `SGS`, `SGA`), and the numbering of the car's parts, which counts the
  spectators the original loads before the car (`rbr-standalone/src/handles.rs`).
- The rally school: its maps, its speech (`Root/audio.dat`, which RallySimFans renames to `audio.dat.disabled`) and its
  demonstrations (`Root/ghosts.rbz`).
- The retail stages' pictures (`Generic/PC_Generic_1280.bnk`).
- From a RallySimFans install: its stages, BTB stages (`RX_CONTENT/Tracks`), cars with their sound banks, RBRHUD gauges and
  co-driver packs.

Without an install there is no rally school, no retail stage or car, no animals and no birds; a stage without a picture shows
its outline. `scripts/discless-smoke.sh` drives such a setup from an empty player folder and fails on any missing file that
`data/discless-allowlist.txt` does not name.

## What the Add takes

| Kind | Gives | Kept as |
| --- | --- | --- |
| Retail DVD image | Retail stages and cars, the rally school | Copied to `sources/<name>/`, once the player confirms it in the sources list |
| ReRBR pack | One of our cars or stages | `official/` |
| BTB stage, classic stage | A stage | `tracks/` |
| Assetto Corsa track | A BTB stage per layout | Converted into `tracks/` |
| DiRT Rally install | A BTB stage per route | Read in place, converted into `tracks/` |
| NGP car pack | A car: physics, model, sound bank | `cars/` |
| Car skin, sound bank | A skin or a sound for a car that is there | The car's folder, `sounds/<car>/` |
| Co-driver pack, pace notes | Calls and notes | `codrivers/`, `notes/` |
| NGP 7.4.778 | The NGP physics | `NGP 7.4.778/` |

Each kind is one module (`rbr-launcher/src/content/kind`), but for DiRT Rally: nothing is dropped there, the player picks the
install and the routes (`content/dirt.rs`).

## The retail disc

The English, French and German DVD is read. The Spanish, Italian, Czech, Polish, Russian and Chinese editions are CD sets or
untested; a CD set splits the cabinets over its discs and is refused.

- The image is ISO 9660 with Joliet names, holding InstallShield cabinets of version 7 (`rbr_formats::iso9660`,
  `rbr_formats::installshield`, the latter ported from [unshield](https://github.com/twogood/unshield)). The primary
  descriptor has non-zero reserved bytes, which libarchive refuses.
- SecuROM is on the program alone, which is never read. The files read plainly.
- The import copies `Root`, but for its programs and the retail `physics.rbz`, and the groups with stages, cars, pictures and
  characters, about 2.6 GB (`sources::import`). The disc's co-driver is left out.
- The disc is 1.0, which is enough. The 1.02 patch replaces whole files, and of the data only one script, `strings.rbz` (keys
  never shown), five car shaders (we draw with our own) and two new `.ini` files.
- `rerbr --extract-test-data` reads the same disc and the patch for the tests.

## Our packs

[docs/packs.md](../docs/packs.md) defines a pack and says how the launcher offers and installs one.

- **What.** Our own work only. Converted stages and community content are never published.
- **Where.** The public repository `rerbr-content` holds the manifests, pictures, licences, the signed list and `publish.py`.
  The archives are its release assets, one release for each version.
- **The list** is read from `raw.githubusercontent.com`. GitHub's API limits calls for each address, and Pages redirects to
  another domain. The list holds full URLs, so the archives can move without a new launcher.
- **Trust.** The list is signed (Ed25519), and it holds each archive's and picture's SHA-256. `KEYS` in
  `official/catalogue.rs` is a list, so a new key can ship a release before it is used. The private key is in no repository.

## Decisions

| Choice | Why | What would change it |
| --- | --- | --- |
| A file every install has alike is read from the built-in copy only | One behaviour with and without an install | An install found that changes it |
| Small tables of game data may be committed, assets never | A number table is functional data, a texture or a sound is a work | - |
| A disc is copied once, an install is read in place | The image can go afterwards; the player keeps an install anyway | - |
| No rally school without an install | Its maps and speech are assets | A school of our own |
| The packs' archives are GitHub release assets, not Git LFS or a server of ours | No limit on traffic or on a release's size; files up to 2 GiB | A limit; Cloudflare R2 is the way out |

## Open

- Times, ghosts and replays do not carry a pack's `driving` counter, so times on two versions that drive differently are
  compared. Packs with a raised counter are published.
- A full offline download of all packs.
- The Spa stages are unpublished: their credits (SPW, OpenStreetMap, the CC BY models) have to be written, and Google's terms
  read on what was measured from Street View (`rerbr-tracks/notes/track-maker.md`).
- CD editions: volumes over several images, with an image to test on.
- A car or RallySimFans plugin from a second RallySimFans source is not found.
- A classic stage is not drawn without an install: its textures are looked up through `Maps/TextureFilenameMap.dat`, and the
  viewer stops when that file is missing (`Stage::load_textures`).
