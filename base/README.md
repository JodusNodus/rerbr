# The fallback data layer (`base/`)

ReRBR plays without the retail RBR disc: only ReRBR, an NGP 7.4.778 download and community content. The game files
that setup still reads from the retail install (`notes/standalone.md`) get our own replacements here, one by one,
as we author them (phase 3). This folder is plumbing only: for now it holds no replacement content.

Rules:

- Only files we author, never game files: no binaries, no retail or community data, nothing extracted from them.
- Paths mirror the game's DOS paths: `base/Maps/Tracks.ini` stands in for `Maps\Tracks.ini`.
- An archive's members are stored as loose files at their member path: `base/Misc/prime.lsp` stands in for
  `misc.rbz` → `Misc/prime.lsp`.

Lookup (`rbr_formats::data::Data`): the skin, the 1.02 patch, the install, the install top and the car root win, in
that order; `base/` answers last. While an install is present, nothing changes.
