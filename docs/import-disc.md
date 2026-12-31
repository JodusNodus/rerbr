# Importing the disc

If you have the Richard Burns Rally DVD and no installed game, ReRBR can take the stages, the cars and the rally school from
the disc's image.

1. Choose the `.iso` with **Import disc image…** in Settings > General, or on the first start's page about the game. You can
   also drop it, or the disc's folder, on the launcher.
2. ReRBR copies what it uses, about 2.6 GB, into your files' folder. Nothing on the disc is installed or run.
3. The disc is then in the list of games in Settings > General, like an installed one. The image is no longer needed.

The retail cars drive on NGP 7's physics, which is not on the disc. Settings > General > Physics downloads it.

An error or Cancel changes nothing, and an earlier import stays as it was. Importing an image of the same name again
replaces its copy.

## Which discs work

The DVD with English, French and German works. Other DVD editions are not tested. A CD edition, with the game on several
discs, cannot be imported.

## On the command line

```sh
rerbr --import-disc "Richard Burns Rally.iso"
```

The copy goes into `sources/Richard Burns Rally/` in your files' folder, named after the image.
