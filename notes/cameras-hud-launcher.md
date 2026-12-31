# Cameras, HUD and launcher

What stands around the drive: the camera views, the HUD and the launcher. None of it writes the physics. The game's
behaviour is from the 1.02 exe, the look is ours. The code's own comments hold each part's rules; here is what goes
across parts, the choices and what is open. Race clock, saves and steering: [gameplay.md](gameplay.md). Drawing:
[renderer.md](renderer.md). Volumes and voices: [sound.md](sound.md).

## Cameras

| Part | Where |
| --- | --- |
| The game's chase camera (mode 1) and start orbit (mode 10) | `rbr_render::game_camera` |
| The views C steps through: in-car, bonnet, bumper, chase; the seat shake and the cockpit eye's place | `rbr_render::views` |
| The lock to the horizon | `rbr_render::head` |
| What the player set, for a car and for every car | `rbr_render::camera_prefs` |
| The helicopter's and a recovery's cameras (ours) | `rbr_render::rescue`, `rbr_render::recovery::camera` |

- The original has one camera host whose mode picks the builder each frame (`rbr-recomp/notes/cameras.md` section 2).
  Not ported: mode 0 (application states 1 and 7), 2, 6 and 9 (reached through a replay's payload only), 4
  (`Cam_bonnet2`), 7 (the `.dls` track cameras, whose records `rbr_formats::markers` reads) and 11 (the fly-in, which no
  1.02 code sets). Our recovery camera stands in for mode 13.
- The field of view is ours and horizontal: one for the in-car, bonnet and bumper views (`--fov`), one for the chase
  (`--chase-fov`), 30 to 120 degrees. On triple screens it is the centre screen's, on a curved panel the whole panel's.
  The HUD and the menus go on the centre screen, or the middle of the panel.

### Stage edits over a socket

`viewer <track folder>/track-1_M --edit FILE --serve SOCKET` changes a built stage's edits (`rbr_stage_edits`), which
rerbr-tracks' build applies. It reads the stage's collision and writes FILE, never the stage. The commands are in
`viewer --help` and `bin/viewer/serve/edit.rs`, what they do to a stage in `rerbr-tracks/notes/track-maker.md`.

## HUD

The rules are in `rbr_render::hud::model` (the traced ones named there), the look in `hud::stock`, the pause menu's
pages in `hud::menu` and the modules beside it. A recorded drive has only speed, gear, engine speed and the controls.

- Colour says something or is left out: green ahead, red behind, amber a penalty or a message, a red plate FALSE START
  and WRONG WAY.
- The pace card follows the co-driver's call, so its timing is the "Call ahead" setting's. A modifier call (cut, long,
  tightens) marks its corner's icon and is no note of its own (`hud::pace::MOD_REACH`).
- The pace stack at the right edge shows as many notes ahead as `PN_STACK` says. The original's loop stops one short.
- The result comes up when the race is over: at the end marker, at a stop in the finish zone, or 20 s past the line. The
  road is clear until then.
- The tyres' part (`tyres`) reads the car record's wheels, so it shows NGP's tyres and ours by one rule. The trace part
  comes from the drive's frames, so replays and recordings have it too.
- `cargo run -p rbr-render --example pace_sheet` draws every pace icon.

### RBRHUD gauges

`rbr_formats::rbrhud` reads the plugin's data and `rbr_render::dials` draws it. The plugin itself is not traced.

- A car's gauge comes from the game install's `Plugins/RBRHUD`, read in place, also for a car copied into ReRBR's
  folder.
- A model may bring its own in `Cars/<car>/gauges/` ([docs/cars.md](../docs/cars.md)). One installed in RBRHUD wins.
- A model with needle meshes names them in `<model>_gauges.ini` (`rbr_formats::car_gauges`), which `rbr_render::needles`
  turns. Both kinds read the same values (`dials::Values`).

## Launcher

`rbr-launcher/src/main.rs` describes the pages and the command line. Start runs `viewer`, which runs `rbr-standalone
--live`; the arguments are built in `command.rs`, and `rerbr --command` prints them.

### Rules across the pages

- ReRBR stands on its own: no RBR install and no NGP is normal, never a warning. Without a usable NGP 7.4.778 a drive
  runs on Physical and the saved choice stays. Only having no car or no stage blocks a drive (`Form::lacks`).
- No game folder is ever written. What is downloaded or added goes into the player's folder.
- At its start the launcher reads the signed list of packs and looks for a newer release. No content and no program is
  downloaded before the player asks.
- Everything added goes through one Add (`content/`): a container is a `source`, a kind of content a `kind`. A stage or
  a pack is built in a hidden folder and renamed into place whole.
- Every setting is saved by one rule (`Form::save_changes`): what the form holds differs from what was last written.
- The viewer writes the same settings file while it drives: `[camera]`, `[ffb]`, `[ffb_cars]`, `[ffb_load]`, and in
  `[launcher]` the HUD's, the fields of view's and the volumes' keys. The launcher rereads them when the viewer exits.
- A car is known by its key (`catalog::pack_key`), the same for RSF's copy and an added one, which are listed once.
  Favourites, recent picks and the selection go by name, so two cars of one name are one there.
- A page is made for 1024x640 to 2560x1440 (`responsive.rs`). `rerbr --screenshot DIR --screenshot-size WxH` draws every
  page and prints `OVERFLOW` for what runs past its space. The championship's itinerary strip does by design. The check
  does not see neighbours overlap: look at the pictures, in every language.
- While the viewer runs, the launcher's joysticks are closed: DirectInput gives a force-feedback wheel to one exclusive
  open.
- The Circuit page is behind `RBR_CIRCUIT=1`: it is not released.

### The player's folder

`rbr_btb::player::player_folder` finds it; Settings can move it (`data_folder.rs`).

| Path | What |
| --- | --- |
| `launcher-settings.ini`, `sources.ini` | The settings; the game folders in order |
| `tracks/`, `cars/`, `vehicles/` | Added stages; gvrc.de's NGP cars; cars that are a `car.json` folder |
| `official/` | ReRBR's packs (`docs/packs.md`) |
| `codrivers/`, `notes/`, `skins/<car>/`, `sounds/<car>/` | Voices, stage notes, a car's skins, a car's own sound bank |
| `sources/<name>/` | A disc image, imported once |
| `NGP 7.4.778/` | NGP's DLL and archive |
| `setups/<car>/<surface>_<name>.lsp` or `.json` | Setups for NGP (RSF's naming) and for Physical |
| `NGP/SavedGames/`, `NGP/GhostCars/` | NGP's records, profiles, championships and saved ghosts |
| `NGP/SavedGames/physics/<id>/` | The same of another physics, by its line |
| `ghosts/<physics>/<class>/<road>/` | The best ghosts |
| `replays/`, `videos/`, `times.tsv` | Drives, exports, the log of finished runs |
| `championship/` | What goes to and comes back from a championship's stage |
| `Upscaler/`, `simhub/` | The texture upscaler with its cache; the definition SimHub reads |
| `btb/`, `pad/`, `cache/`, `logs/` | Made again when gone; a move leaves them |

### Replays

A replay holds the viewer's command line and the drive's frames; watching one runs the physics again
(`rbr_recording::replay`). Beside the `.rrp` stand the files the next drive would overwrite or the install could change:

| File | What |
| --- | --- |
| `.rrp.setup`, `.rrp.damage` | The setup and the damage the drive started with |
| `.rrp.physics` | The physics' full version. Another one is refused, a patch too |
| `.rrp.fingerprint` | Hashes of the stage's and the car's physics files. On other files it plays, and an error names them |
| `.rrp.splits` | The result, or how the drive ended |

A restart after the finish starts a new replay, one before it starts the same replay over. Times, records and ghosts are
kept by the physics' line (major.minor), so a patch keeps them.

### Car setups

Each physics has its own page and its own setups: NGP edits the game's `.lsp` keys, Physical the car description's
values (`setup_page/physical.rs`). The surface is the car spec's: a player may pick Gravel on a tarmac stage, which is
kept per stage (`gravel_setup_maps`) and goes to the editor, the Auto tyre and `--surface`. A car with no NGP data has
the Physical page only. What the NGP page's hints rest on stands at `setup_page/editor.rs` `hint`.

### `[telemetry]`

`udp = ADDR:PORT` sends NGP's packet ([ngp.md](ngp.md)), `simhub = ADDR:PORT` SimHub's
(`rbr-standalone/src/live/simhub.rs`). SimHub's definition of ours is `data/simhub/ReRBR.simdef`. The launcher
registers it on Windows (`simhub.rs`); elsewhere the player copies it (README). Not sent: steering wheel angle, oil
pressure (the definition gives no unit), damage, slip, lock, lights, wipers and best time.

### Texts and languages

How a text is written and a language added: [docs/development.md](../docs/development.md#texts). English in every
language: 1.02's string table (lessons, service park), errors made in the format and converter crates, the lines of a
co-driver import, and season news and rally names already saved. The Rally page's Setup row and the Cars page's
filters have no room to spare for long words.

## Decisions

Where no reason stands, it is the owner's choice.

| Choice | Reason, and what would change it |
| --- | --- |
| The HUD's parts are placed and sized while driving, by dragging, not in the launcher | |
| No g-force part, no camera name, none of the game's 3D notes | The g-force part was of no use on the drive |
| No editing window over a built stage, only the socket | Scripts use the socket; nobody used the window |
| The pause menu has the whole window, not the HUD's 16:9 middle | There its panel had a hard edge on the view and dimmed only the middle |
| The co-driver is picked by voice, which plays the style it has the most takes for | A downloaded pack holds one call style |
| A stage's notes are picked by themselves (`codriver_packs::pick_notes`) | |
| No setup slots; 1.02's own setups are not read | 1.02's are made for its cars' ranges, not NGP's |
| Stages show no release date; Newest sorts by map number | RSF numbers its maps as it adds them |
| Only what is dropped or chosen is added; the Downloads folder is not looked through | |
| Native Wayland takes no dropped files, rather than forcing XWayland | winit 0.30 has no drag and drop there. A winit that has it changes this |
| SDL3 reads the joysticks off Linux and the menus' gamepads | gilrs-core found no DualSense on macOS 27, wired or over Bluetooth |
| An update downloads the whole release, no zsync | Of a 74.9 MB AppImage zsync reused 26 % from the release before and 12 % from the one before that |
| A release's package is signed with a key that is not in CI | A GitHub account alone cannot ship a program |
| Every error of a drive opens the report panel, not only a crash; nothing is sent | |

## Open

- SimHub's packet has not been tried in SimHub.
- An update has not been installed on Windows. One test, on a running program, runs only in CI there.
- The joysticks' axis and button order through SDL is unchecked on macOS and Windows.
- No archive from RBR Skins Center has been tried in the skin import, only an RSF skin and a made one.
- A fullscreen resolution below the monitor's has not been judged by eye.
- HDR on Windows and Linux is behind `RERBR_HDR=1`.
- The force feedback page's Device list has only been seen closed.
- A car that is a `car.json` folder, ours too, is no championship car: the field's pace reads an NGP pack's files
  (`championship_page::car_pace`).
- Whether RSF itself takes the `[Cam_*]` sections of a `<car>_personal.ini`, as we do, is not traced.
- RBRHUD's `Pulse` effects are not drawn, and its `Damage` elements show the body's damage for every part.
- Some hints of the NGP setup page are rules of thumb nobody has checked on a car (`setup_page/editor.rs` `hint`).
