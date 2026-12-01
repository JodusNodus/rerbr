# The base layer (`base/`)

ReRBR plays without the retail RBR disc: only ReRBR, an NGP 7.4.778 download and community content. The game files
that setup still reads from the retail install (`notes/standalone.md`) get our own replacements here, one by one,
as generated tables (phase 3b). This folder is compiled into the binaries (`rbr_formats::embedded`, via a build
script); nothing is found at run time, so nothing can go missing, and `scripts/package.sh` copies nothing.

Rules:

- Only small functional game data we author, as generated tables with a generator script and a test against the
  retail file (`scripts/gen-base-tables.py`): no binaries, no retail or community data, nothing extracted from them.
  Assets (textures, models, animations, sounds, speech, binaries) may not be committed.
- Paths mirror the game's DOS paths: `base/Maps/Tracks.ini` stands in for `Maps\Tracks.ini`.
- An archive's members are stored as loose files at their member path: `base/Misc/prime.lsp` stands in for
  `misc.rbz` → `Misc/prime.lsp` (that one is already a Rust table, `rbr_formats::prime_lsp`, and stays there).

Lookup (`rbr_formats::data::Data`): the skin, the 1.02 patch, the install, the install top and the car root win, in
that order, by path; the embedded base answers last, through the bytes API (`Data::read` for files, `Data::member`
for archive members), traced as `embedded`. `Data::resolve` never returns the embedded files (they have no path).
While an install is present, nothing changes.
