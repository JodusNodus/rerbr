# Importing the disc

For players with the Richard Burns Rally DVD and no install. The launcher's **Import disc image…** (Settings ›
General, or the first start's page) reads the disc image and copies what ReRBR uses into your files'
folder, once: the stages and the rally school's maps, the cars, the sounds (`audio.dat`; not the original
co-driver's voice, which cannot call every pace note), the HUD and stage pictures and the other content. The image is only read and can go
afterwards. It becomes a source in the list, like an RBR or RallySimFans install. NGP is not on the disc:
Settings › General › Physics downloads NGP 7.4.778 for you. The retail cars need it.

## On the command line

```sh
rerbr --import-disc ~/Downloads/"Richard Burns Rally.iso"
```

It prints its steps, writes `<your files>/sources/Richard Burns Rally/` and adds it to the sources
(`<your files>/sources.ini`).

## What it does

The image is read as it is (ISO 9660, the installer's InstallShield cabinets, no patch): nothing is installed and
nothing on the disc runs. It copies the installer's `Root` files (but its programs and the retail `physics.rbz`) and
its content groups (`Maps`, `Cars`, `Generic`, `SGA`, `SGS`, `Textures`, `PixelShaders`, `VertexShaders`,
`sescenes`), laid out as an installed game: about 2.6 GB. It first checks a few known files and stops before writing
when the image is not the game.

The work happens in a temporary folder beside the import, which takes its place at the end. After an error or Cancel
it is removed, so an earlier import stays as it was. Importing the same image again replaces its copy.

It reads the layout of the English, French and German DVD; other DVD editions may differ. CD editions (the cabinets
split over several discs) are refused. Only the InstallShield cabinet versions of this disc
(6 and later) are read.
