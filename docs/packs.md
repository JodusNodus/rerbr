# ReRBR packs

A pack is one of ReRBR's own cars or stages as an archive with a version, kept and updated apart from the game. It is
an ordinary car folder ([cars.md](cars.md)) or BTB stage folder with one more file in it, `rerbr-pack.json`, the
manifest. How they are published: [the sources note](../notes/sources.md#our-packs).

## Getting one

The launcher holds no car or stage of its own. Its first start shows the published packs as cards, with every car and
the Playground ticked, and gvrc.de's NGP cars as a list under them. Tick or untick what you like, and get it all in one
download while you finish, or skip it. Get more cars… and Get more stages… show the published packs as cards with a
picture and their size. Click a card for all its pictures, its licence and credits. A download cut short goes on where
it stopped. No pack is downloaded before you ask. A pack that needs a newer ReRBR than yours is dimmed, says which one,
and has Update ReRBR in place of Download; while an older version of it still plays, you get that one.

A player who had ReRBR from before there were packs sees the same page once, when the launcher first reads the list; the
car that version had built in is ticked as an update. Not now goes on without them, and the sidebar's card below keeps
naming them.

The launcher reads the list when it starts. The sidebar then has a card, on every page:

- when installed packs have a newer version, with a button that downloads and installs them all;
- when packs were published since you last looked, with Show, which opens them. They are marked New there. Looking at
  them, or the card's ×, dismisses it.

## Installing one

Drop the pack's `.zip`, or its unpacked folder, on the launcher window, or pick it on the Import page. It is installed
to `official/vehicles/<folder>/` or `official/tracks/<folder>/` in your files. Another version replaces the installed
one once it is copied whole and opens; if anything fails, the installed one stays. Dropping the same version again
repairs it. The Cars and Stages pages remove a pack as they do an added car or stage.

When the same folder name is there twice, the launcher lists it once: your own copy in `vehicles/` or `tracks/` first,
then the pack's, then the stage in a game folder.

Earlier versions of ReRBR had cars built in and kept a copy of each in `vehicles/`, with a `builtin-version` file. Such a
copy keeps driving as it is and counts as version 0 of the pack of its name: the launcher offers that pack as an update, and
removes the copy once the pack is installed.

## The manifest

```json
{
  "format": 1,
  "id": "playground",
  "kind": "stage",
  "name": "Playground (rerbr)",
  "about": "Free roam on gravel and tarmac",
  "version": "0.41.0",
  "folder": "Playground (rerbr)",
  "driving": 1,
  "min_rerbr": "0.1.0-alpha.12",
  "licence": "GPL-3.0-or-later",
  "credits": ["Larch tree by Georgeous (sketchfab.com/intice184), CC-BY-4.0, changed by ReRBR"]
}
```

| Field | Meaning |
| --- | --- |
| `format` | 1. A launcher refuses a higher number than it knows |
| `id` | The pack's name for good: lowercase letters, digits and hyphens. A car's is its car id |
| `kind` | `car` or `stage` |
| `name`, `about`, `version` | What the player sees, `about` in one line. A published version never changes: a fix is a new version. The pictures are not the pack's: they are in the published list |
| `folder` | The installed folder's name. Times, ghosts and setups are kept under it, so it stays the same in every version |
| `driving` | A counter. Raise it when a version drives differently (the road, its grip, the car's physics), so that times from before can be told from times after. A change of looks or sound leaves it. No program reads it yet: today the times of both versions stand in one list |
| `min_rerbr` | The oldest ReRBR that plays it. A car's is the one it is packed with: `rerbr --pack` takes no other |
| `licence`, `credits` | The pack's licence, and a line for each work in it whose licence asks for credit; `[]` for none |

All of them are needed; a field a launcher does not know is ignored.

## Making one

The manifests, the licences' texts and the published list are in
[rerbr-content](https://github.com/JodusNodus/rerbr-content), whose `publish.py` runs this:

    rerbr --pack FOLDER MANIFEST OUT [TEXT…]

It writes `OUT/<id>-<version>.zip`, with each licence's `TEXT` in the pack's `licences/`, and prints its size and
SHA-256. It first installs the archive into a temporary folder,
so a pack the launcher would refuse is not written, and it never writes over a version that is there. The same files
give the same archive. Hidden files, symbolic links and programs are left out.

For a car, `FOLDER` is the finished car, which rerbr-cars' `./car pack ID` passes. For the Playground it is the BTB
folder its generator writes (`target/playground/Kiln_Yard` in rerbr-tracks); its `version` is the one in that folder's
`track.ini` and a patch number.
