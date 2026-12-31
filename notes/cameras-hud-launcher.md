# Cameras, HUD and launcher

Presentation around the race: none of it writes physics. The game's behaviour is from the 1.02 exe; the look is ours
unless stated. Gameplay timing: [gameplay.md](gameplay.md). Detail dropped here: rbr-recomp `notes/cameras.md`.

## Cameras

Chase builder, settings and start orbit in `rbr_render::game_camera`; car views in `rbr_render::views` (modes 1, 3,
4, 5, 8, 10, 13, CH_CAM, seat shake); the helicam in `rbr_render::rescue` (ours), a recovery's in `rbr_render::recovery::camera` (ours, for mode 13); the go in
[gameplay.md](gameplay.md). Mode numbers are the game's.

- One camera host (`E15CamHost`, app +0x70): mode +0x00, matrix +0xcc, FOV in degrees +0x2c0, near +0x290, far +0x294 (300.0).
- `CCamera::Tic` runs the mode's builder, then `M7320` (0x487320) emits `CSigCamera` (matrix, velocity, FOV in radians, near, far, two flags); a mode change emits `CSigCameraModeChange`.
- Unported builders: mode 0 (0x4849c0), mode 4 (`M5120` 0x485120), modes 6 and 9 (0x486290, 0x485090).
- `CH_CAM` (action 9, `M487840` 0x487840) cycles 1, 3, 4, 5 in a race, 7 too in playback; blocked while the helicopter flies and in mode 13.

- Track cameras (mode 7, `.dls` table 3, builder 0x489f70; formats parsing in `rbr_formats::markers`): look-at,
  FOV, flag, mode word, znear; look-at -15/-16 give mode 4, -14 mode 1 (not in render code).
- Mode 11 (`M8690` 0x488690) is the fly-in; no code sets it, so 1.02 has no fly-in. Modes 2, 6, 9 are replay payload
  only. Mode 0 covers states 1 (with `m_unk10`) and 7. The mode-13 flip camera uses FOV 75 (not in render code;
  ours replaces it: [renderer.md](renderer.md), "Recovery").

### Ours: the viewer's views

Ours views, nudges and FOV rules in `rbr_render::views`; the chase's field of view is 65 degrees unless set
(`viewer --chase-fov`, launcher Camera page, 30 to 120 like `--fov`; `Playback::chase_fov`); the pace stack shows
`PN_STACK` notes ahead (the original's loop stops one short, so its 4 showed 3), up to 8 in the viewer and launcher
(the game's slider stops at 4); the launcher's co-driver "Call ahead" goes to 15 s (the page stopped at 8); choices in `rbr_render::camera_prefs` (`[camera]`,
`viewer --cameras`).

- Look back (2026-11-16, issue #7): the key's swing (`Follow::look_back`, 0 forward to pi behind) also turns the cockpit,
  bonnet and bumper views about their eye (`Playback::lens`); until then it turned the chase only, so in the cockpit
  the key did nothing. The bonnet and bumper eyes also move to the model's back (`Mounts::rear`, `BUMPER_AHEAD` past
  it; the move follows the swing, half way at a quarter turn) so they look down the road from the rear instead of
  at the car's own body (the bumper's was its number plate).
- Whether RSF itself applies `<car>_personal.ini` `[Cam_*]` overrides is not traced (the loader is
  `rbr_render::car::camera_sections`). One looking more than 30 degrees to the side is not taken (the Porsche 911 GT3
  RS (2010) RGT pack ships a `Cam_internal` 60 degrees left; the 43 installed others are within 5, 2026-11-01).
- Cockpit eye lowered when the view's middle is blocked (ours, 2026-12-18): `views::cockpit_shift` also tries the eye
  up to 0.1 m lower, in 1 cm steps, when no step back is clear along the middle lines (`COCKPIT_LOOK`); where only the
  frame's edge is blocked (a roof near the top edge) the eye stays at `Pos`. The RSF Lotus Exige's `Cam_internal` lies
  0.05 m under its roof, 0.2 m ahead of its seat back (the seat's top is level with it), in the plane of the header and
  roof bars: no step back is clear; 0.08 m lower and 0.15 m back is. Of all RSF cars only it and the Alpine A110 moved
  (the Alpine 0.02 m down, 0.25 m back: its nearest surface in the frame 0.26 m, now 0.41 m). `cockpit_survey` prints
  the drop.
- The X-key adjust mode is gone; an old `camera adjust` line is ignored (not in code).
- Field of view on the pause menu's Camera page (ours, 2026-11-08): the shown view's, in 1-degree steps over 30 to 120;
  the cockpit, bonnet and bumper share one (`--fov`), the chase has its own (`--chase-fov`). Written at once to the
  launcher's `[launcher] fov` / `chase_fov` (one setting with the Display page's sliders; the launcher rereads it
  when the viewer exits). Reset leaves it.
- Triple screens (ours, 2026-11-08, [renderer.md](renderer.md#triple-screens-ours-2026-11-08)): `--fov` and
  `--chase-fov` set the centre screen's field of view; every camera, the start orbit and the helicam included, draws
  the three; the HUD and the menus go on the centre.
- Curved panels (ours, 2026-11-23, [renderer.md](renderer.md#curved-panels-ours-2026-11-23)): `--fov`, `--chase-fov`
  and the Camera page set the whole panel's field of view, converted to the centre segment's in `Screens::screens`
  only; the HUD and the loading screen go in the middle, at most 16:9 wide, the pause menu over the whole panel
  (`Running::layout`).
- Lock to horizon (ours, `rbr_render::head`, 2026-12-28, replacing the "Head motion" switch): how level the cockpit,
  bonnet and bumper views stay, 0 (Off: fixed to the car) to 100 % in steps of 5, one setting for the three and for
  every car, on the physics clock (same at any frame rate, in replays and videos). 15 % is the default: the cockpit's
  feel since 2026-11-01, which the bonnet and bumper had not. The lock's share of the roll is levelled; the quick
  pitch and roll go sooner (60 % of them at the default, all at 100 %), against an up that follows the car's in 0.25 s
  (default) to 1 s (100 %), so on a hill the view still looks along the road. At most 6 to 30 degrees from the car, and
  less from 30 degrees of lean to none at 120: in a rollover the view goes with the car, at most 2.7 times as fast
  (modelled at 60 to 300 degrees/s; the tests hold 120). Tuning constants are game feel, not measured. A look into
  corners and slides was dropped (user, 2026-11-01: motion sickness).
- Camera shake (ours, 2026-12-28): how much of the seat shake moves the cockpit's eye, 0 to 100 % (the default, the
  game's); the crew still leans by all of it.
- Both are rows of the pause menu's Camera page above the car's own (Reset leaves them) and of the launcher's Display
  page, kept as `[camera] lock_to_horizon` and `camera_shake` in percent; an old `head = off` reads as a lock of 0.
- Cockpit choices (ours, `camera_prefs::Cockpit`): `[camera] driver = on` draws the driver's arms in
  the cockpit view (off by default, user's call 2026-11-10), `codriver = off` and `wheel = off` leave the co-driver and
  the car's steering wheel out of it (each on by default), from the same two pages. The launcher's `hide_wheel` of before is read as `wheel = off` and no longer
  written; `viewer --hide-wheel` still hides the wheel whatever the file says.

### Ours: the stage edits (`viewer <track folder>/track-1_M --edit FILE --serve SOCKET`)

The editing window (a free camera with tools, panels and an asset browser) and the old review mode (`--review`) were
removed (7 Dec 2026): no one used the window, scripts use the socket. `--edit` without `--serve` is an error. What
stays is the serve commands over the stage's edits file (`rbr_stage_edits::Edits`; `rbr-track-maker build --edits FILE`
applies it): `edit` (add, move, set, remove, undo, redo, save), `map`, `objects`, `where`, and the library models
drawn in `shot` (rerbr-tracks' `notes/track-maker.md` "Editor map", "Model preview"). Presentation only: it reads the stage's
collision (for the models' footing) and writes FILE, never the stage or the physics. Code: `bin/viewer/edit/` (`geo`
frames and the ground probe, `state` the edits with undo, `library` the props index, `preview` the models, `map*`,
`objects`), `serve/edit.rs` the commands, `line.rs` the driveline for `goto` and the map.

## HUD

Model and rules in `rbr_render::hud::model`, sprites in `hud::pace`, layout in `hud::stock`, parts in `hud::mod`
(`viewer --hud-hide`, `--hud-show`); split references in `hud::splits`. A recorded drive shows only speed, gear, rpm and controls.

- Pace symbols (ours; `hud::stock::pace_vector`, for everyone since 2026-12-02, approved by eye): vector icons drawn
  in code for all six corner grades and the eight other kinds (text calls keep their words). Corners are long
  box-height arrows (straight run, circular bend of 10/28/48/70/95/180 degrees for 6 to H, a small number badge at the
  foot); a smooth-S twisty, narrows with a direction arrow, a hump crest (bump and jump share it), three ford waves, a
  caution triangle, double-chevron flat, an arch bridge and a dashed straight. Same box/tint/alpha and left mirroring
  as the sprites, a dark outline under each stroke (alpha-scaled like the colour). Each kind has the sprite's own base colour (`base_colour`, measured from the menu bank: green easy 1-2, flat, straight; yellow 3-4, twisty, narrows, crest; red 5-6; orange caution; blue water; bridge white as the sprite is near black) times `symbol.colour`, as the sprite's texels are. The menu bank's `GEN_BOX_PACE_VERSION1_*` sprites are not read
  (`viewer --retail-pace-icons`, the A/B, removed 2026-12-03, user decision). Contact sheet: `cargo run -p rbr-render
  --example pace_sheet` (`--scale N`, `--out FILE`).
- Pace card (ours, 2026-12-02; `hud::stock::card`, state in `HudModel` `Card`): the default pace display, replacing the
  old centre note. One card under the progress bar (the `pace` part, movable and scaled with the HUD): only the
  call's symbol with its marks and the metres left (snapped as the game's countdown): no bar, no words (simplified
  2026-12-02 on the user's call). It appears with the call (the same `callout` as
  the note and the stack, so it follows the audio call time), fades in over 0.25 s and out over 0.5 s from the car
  passing the note's distance (a note without one holds 4 s); nothing is drawn between calls, a new call replaces it.
  The "then" chip shows the next key within 120 m of the shown note (distance only: a time rule would need the speed
  ahead), at any distance when the call is linked (a custom co-driver's fired call ending with an AND, INTO or ONTO,
  `HudCall::link`, or such a note between it and the next symbol note), with a small arrow between card and chip; the chip is the next symbol alone (no word, distance or marks).
  The link words and the plugin's modifier calls (CUT, DONTCUT, LONG, TIGHTENS, TIGHTENSBAD, MAYBE) are no notes of
  their own, on the card or the stack (`pace::custom_symbol` gives none): a modifier marks the corner before it within
  2 m (LuppisV3's 1110 files write every one 0.1 m after its corner, a second 0.1 m after the first; a few 0.1 m
  before it, which then mark the next corner), with the 1.02 modifier bits of the key's flags, as bold marks in a column
  down the corner icon's outer side, at most two, most important first (`Mods::shown`, `pace_vector::marks`:
  don't cut a barred ring, else cut a chevron; tightens a hook, bad with a dot; long an arc; maybe none); the sprite
  path (A/B) has none. `viewer --pace-card off|card|then` (default then), `--pace-card-scale 50..200`; the launcher's Pace card row
  (`pace_card`, `pace_card_scale`). `--pace-stack N` stays the right-edge column (classic, 0 by default); not on the
  pause menu's HUD page.
- The game's 3D notes (`AID_MARKER`) are not drawn (dropped 2026-10-27).
- The minidash and digidash art is not drawn (not in code).
- Telemetry parts (ours, 2026-11-12; `hud::telemetry`, drawn by `hud::stock::telemetry`), off unless shown: `viewer
  --hud-show tyres,trace`, the launcher's HUD parts, kept as `[launcher] hud_show` beside `hud_hide`.
  - `tyres` (live drives): each tyre's 0.6 surface + 0.4 tread temperature, the tyre step's weights, green at full
    grip, towards blue below and red above the tyre's best `RubMyFct` temperature as its temperature grip falls to
    0.85, with the tread worn under it (the mean of its eight sectors' wear, percent). From CAR1's wheels
    (`rbr_recording::car`), which `rbr-standalone` reads from the tyre frames after the step; under `--physics physical` from our tyre (`Car::tread_reports`: the tread's temperature in both fields, the grip factor, the middle of the compound's window, the share of the tread worn; `notes/tyre-catalogue.md` "Tyre wear"). Corolla, gravel,
    track-54_E: 56 °C at the start line, 0.3 % worn by the launch and still 24 s in. Not tried under
    `experimental`.
  - On Physical, the Tyres panel shows the current CAR1 gauge pressure in bar between tread
    temperature and wear. Snow tyres show pressure alone. The panel follows the player's HUD choice.
  - `trace`: the pedals and the steering over the last 10 s, at the bottom left (the car's status moves over it), from
    the drive's frames, so a recorded drive and a replay have it too.
  - A g-force part was dropped the day it was added (user decision 2026-11-12: not useful); `g` in a kept `hud_show`
    or `hud_layout` names nothing (`Part::RETIRED`).
- Layout and size (ours, 2026-11-12; `hud::layout`): each movable part (its own `Part::carrier`: clock with the passed
  split and the ghost gap, progress, pace note, dial with its pedals, car state, messages, tyres, trace) has an
  offset in points of the 720-point screen from where the look puts it, and the HUD a scale of 50 to 200 %; a part
  scales about the corner or edge it stands at (`Part::pivot`) and is kept on the screen. `viewer --hud-layout
  PART:X,Y;...`, `--hud-scale PERCENT`; `[launcher] hud_layout`, `hud_scale`. `Stock` draws a part, then moves and
  scales its shapes (`placed`). The race's
  calls and pages, the pace stack and the frame rate neither move nor scale.
- The look (ours, 2026-12-28; `hud::stock`): the menus' font (Geist, `rbr_render::fonts`, egui's own families too) and
  dark panels; figures in the heavy face, each digit in a cell of one width (`figures`), their names and units small and
  dim; colour only where it says something: green ahead, red behind, amber a penalty or a message, a red plate for
  FALSE START and WRONG WAY. Before, egui's thin default font drawn four times over for weight.
- The clock is its name over 27-point digits, the thousandths small, with one 22-point row under it for each penalty, the
  ghost gap and a passed split (number, time, difference): 96 points high with both rows, 196 before (user request
  2026-11-12).
- The progress bar (`top::progress`): the distance driven, the bar in the accent with the car on it, the stage's length;
  each split's mark takes its difference's colour once passed. A stage without a start key counts from the driveline's
  start, as its odometer does: until 2026-12-28 it had no bar at all (Joukkovaara, track-21_O).
- The result (`stock::splits::result`), once the race is over (the end marker, a stop in the finish zone, or 20 s past
  the finish line; user request 2026-12-29), so the road is clear from the finish line on: the time with its penalties
  and the difference to its reference, over one table of the splits and the time for this run, its differences, and with
  `--saves` the stage record and the personal best. A retired race says after what time.
- Ghost gap (ours, 2026-11-12; `ghost::passed`, `Session::gap`): with a ghost, a row under the clock has the drive's
  race time less the time the ghost was where the car is, on the nearest segment of the ghost's samples (looked for
  about the last one found, then along the whole path). Shown with `splits`, from the go to the finish, within 30 m of
  the ghost's path. Autopilot against `drive-tanner-corolla.bin`'s ghost on track-54_E: +1.87 s at 12.6 s, the ghost
  about 28 m up the road at 53 km/h.
- Physical 0.1.63 shows LAUNCH above the gear. An amber outline means armed and a solid green fill means the
  lower limiter is selected, independent of GO. The optional last word of CAR1 reports off, armed or active.
  NGP and earlier records omit it. Only armed and active draw (`hud_symbols` shows all three).
- The dial's rim flashes amber at 6 Hz and the gear is lit from the upshift point (CAR1's for the gear, else 5500
  rpm), in place of the lamp dot over the dial (ours, 2026-11-12). It has a mark at each 1000 rpm and no rpm number, the
  speed large under the gear (2026-12-28). The frame rate (`--fps`) is a pill at the top
  right like the distances'. The camera's name is not shown (`Part::View` dropped 2026-11-12, retired like `g`).
- The pause menu (`hud::pause`, its pages and the result's buttons all on `hud::menu`; 2026-12-28): a panel down the left
  side with the stage, the car, the time and the share driven over the rows, those that cannot be chosen left out. Up and
  Down pick, Left and Right change a value, Enter / South selects, Escape / East goes back; the pointer does all of it. A
  question (Restart, Retire, Exit) is two rows, up and down only, and starts on Cancel when it ends the drive. The hints
  name the keys of what was used last (`menu::Device`). The restart key is held 0.6 s while driving. It has the whole
  window, a triple's centre screen, and on a screen wider than 16:9 its rows stand in by a quarter of the extra width
  (110 points at 21:9): in the HUD's 16:9 middle its panel had a hard edge on the view and dimmed only the middle.
- The pause menu's HUD page (`hud::hud_page`, after Camera; user decision 2026-11-12: set while driving, not in the
  launcher), a small panel on the view: Size, Part (all ten), Show this part, Reset (places and size; what shows stays)
  and Back. The pointer picks the part under it and drags it to its place, kept on the screen (user decision 2026-11-12,
  in place of Across and Down rows; the split times move with the clock, the pedals with the dial). While it is open the HUD shows a sample with something in every part and the picked part
  outlined. Each change, and a drag when the button is let go, is written at once to `[launcher] hud_hide`,
  `hud_show`, `hud_scale` and `hud_layout`; the launcher rereads them when the viewer exits and passes them on, and
  has no control of its own for the layout or the size. `viewer --screenshot --pause-menu uuuuue` draws it.
- The pause menu's Sound page (`hud::sound_page`, after HUD, with the drive's sound on; 2026-12-28): a slider for each volume
  ([sound.md](sound.md) "Volumes"), Reset to 100 % and Back, by the keys, the pads or the pointer. The last seconds of the
  drive play over and over while it is open. Written like the HUD page's; the launcher has the same sliders. Tried in a
  sealed window with X key presses and ALSA's null device, and with the pointer. `--pause-menu uuuue` draws it.

### RBRHUD gauges

Data in `rbr_formats::rbrhud`, drawing in `rbr_render::dials` (always on, user 2026-12-28; `viewer --no-dials` for comparisons); check
`rbr-formats/tests/rsf_data.rs` (every sprite and font the configs name is in its atlas).

- A car copied into ReRBR's own folder has no `Plugins/RBRHUD` beside it: its gauges come from the game install's,
  read in place (`load_dials` in the viewer's `scene.rs`; the M3 E36 GrpA drew none before, 2026-11-01).
- Ours: a model folder may carry its own gauge, `Cars/<car>/gauges/` as one variant (`rbrhud::OWN`,
  [docs/cars.md](../docs/cars.md)), for a digital dash. A gauge installed for the car in RBRHUD comes before it.

### Needle meshes (ours)

A model's `<model>_gauges.ini` beside its `.sgc` (`rbr_formats::car_gauges`, written by `rbr-dirt-rally`) names its needle
parts, reading, range, pivot, axis and sweep (the readings: [docs/cars.md](../docs/cars.md)); `rbr_render::needles` turns
those interior parts each frame (`Playback::set_needle_motion`, model space before the pose), in the drive and the
screenshot paths, with the same `--no-dials`. Water, oil, oil pressure and volts ease on the RBRHUD needles' default
spring (`Needles::ease`), the others follow at once. A recording without a live process has no rpm: its tach stays at rest.
The needles and the RBRHUD gauges read the same values (`dials::Values`): the oil from CAR1's engine, which
only our car fills; without them, 95 °C and 4 bar while the engine runs.

## Launcher

Drizzle selects heavy cloud, light rain, damp ground and no fog. Flurries keeps light fog. A saved mix with
explicit fog keeps it (`drive_page::looks`, 2026-12-21).

Pages and policy in `crates/rbr-launcher/src/` (`main.rs` doc: command line, weather rules, volumes, co-driver
sources). Start runs the viewer with `rbr-standalone --live --boot` as child processes (`command.rs`).

- ReRBR stands on its own (user, 2026-12-24): no RBR install and no NGP are normal, never a status or a warning. Without a
  usable NGP 7.4.778 (`Form::find_ngp_problem`: no archive, or its DLL) the drives run on Experimental (Physical)
  (`Form::drive_physics`), the saved choice kept for when it is there; only `--physics ngp` is then refused. What blocks a
  drive (`Form::lacks`) is no car or no stage, with Get cars… or Get stages…. The launch footer names the physics.
- The window's state goes in `App::exiting`, not after `run_app`: egui's clipboard thread uses the event loop's Wayland
  connection as it ends, and closing the launcher crashed (#39, 2026-12-27; 3 of 3 closes under sway, none since).
- Every setting is saved by one rule (`Form::save_changes`, each frame): what `Form::settings` gives is compared with what was
  last written, so a new setting needs no save of its own. Not in the middle of a drag, while a text field has the keyboard
  or for the place in an open browser. What the viewer or a page writes at once (the force feedback's strength and
  smoothing, `[ffb_cars]`, `[ffb_load]`, `[camera]`) is kept from the file.
- Settings > General > Physics offers NGP 7 (default) and Experimental (Physical). The launcher saves
  `[launcher] physics = ngp` or `physical`. `Settings::parse` migrates the former switch's `experimental`,
  `experimental-brush` and `experimental-path` to `physical`. Existing recordings retain their original profiles.
  The panel links to `docs/experimental-physics.md`. A session override (`rerbr --physics ngp` or `physical`) leaves settings
  unchanged.
  Developer profiles keep no championship results or school verdicts (`PhysicsProfile::keeps_championship`).
  Stage records, personal bests and circuit laps are kept per line (major.minor, a patch keeps
  them; `PhysicsId::line`) in their own folder of `SavedGames` (`SavedGames/physics/<profile>@<major.minor.0>/`, `rbr_standalone::saves`; the player's input filter is still
  read from the profile file in `SavedGames`; the Circuit and Stages pages read the folder of the physics a drive
  steps, `Form::physics_saves`), a replay's finish only compares. Its times and best ghost are kept apart under its version: the quick race's Best ghost is
  one file per physics id, car class and road, `<player folder>/ghosts/<physics id>/<class>/<road>/Best_<map>.ghc`
  (`ghosts::best_ghost`), passed as `--best-ghost` for every physics. The old `GhostCars/Best_<map>.ghc` is no longer
  written; it lists as "Best (before classes)".
- A ReRBR pack's car about to drive on NGP gets a word under its card on the Rally and Circuit pages: it is made for our own physics, with Try
  it, which makes that the saved choice (`PhysicsProfile::suggests_ours`; user, 2026-12-26).
- Experimental (Physical) drives [our physical car](physical-car.md). The command is the quick race's with `--physics physical` (and the car's
  group/year), the player's `--auto-gears` and `--clutch-help`, `--ffb-tyres 25` only with From the tyres on, the Car
  setup page's `--setup`; times, records, ghosts and replays are kept on its own line, labelled "ReRBR experimental
  x.y" (the old experimental's "ReRBR on NGP x.y", `PhysicsId::label`), and its championships on their own season line
  (`keeps_championship`, `season_physics`). A retail slot car drives on it with NGP's archive (`PhysicsProfile::reads_ngp_archive`). The sidebar shows the selected profile. The physical car boots the stage alone: the
  command has no `--ngp-physics` but for a retail slot car and the NGP.dll check does not block its Start (`command.rs` `launch_args`); the readiness
  (`Form::readiness`) asks for NGP's archive and DLL only for a physics but the physical car's, and the car list offers
  every pack and spec car without NGP (`ngp_offered`; the archive's slots only where NGP's archive has them, which the
  physical car refuses anyway).
- The launcher offers no tuning of the brush tyre (user decision 2026-11-13; its Experimental tuning section, the
  `[launcher] tyre_tuning` key and the Drive page's note are gone; an older file's key is not read). `rbr-standalone
  --tyre-tuning` stays for the tyre research ([tyre-evidence.md](tyre-evidence.md)).

- The game's quality settings and music are not offered (user decisions).
- Sources (user decisions 2026-12-03, [sources.md](sources.md)): Settings › General lists the sources in the
  player's order (`sources.ini`, the player's folder first); the first game folder is the game data, the others
  `Data` layers; the plugins and RSF cars come from `Paths::game_root` (`RBR_RSF` when set, else the first RSF
  source, else the game data folder). Before, one game folder (user decision 2026-11-04); a saved `rsf_root` is
  ignored and dropped on save.
- The co-driver is set up on the Co-drivers page, not per drive (user decision 2026-10-29); the drive pages don't show
  or link it (user, 2026-11-18).
- The voice drives the co-driver (user decisions 2026-12-04, over picking the calls first): Co-driver (off or a
  language; 1.02's voice is gone, `notes/sound.md`), then Voice, the built-in one first. Each voice plays its best
  style: the largest share of calls with a take (`codriver::coverage`), a tie keeping the current style, then the
  default (`choices::best`, `Choice::fit`); `PaceNote.ini` names no style. Calls and Said as (`"6 Left"` or
  `"Left 6"`) show only when the voice speaks (60 % of the calls) several styles that say the corners otherwise (the
  built-in pack); Corner numbers (`style_label`, every style file) sits in a folded Advanced. A voice under 60 % in
  every style is listed under a folded "Incomplete voices" with its count ("steve: 139 of 539 calls"); one with no
  take at all is left out. A missing or incomplete chosen voice is said in the summary with a "Use the built-in
  voice" button, never switched. At load (and on a pack switch) a saved style the voice does not speak (not its best,
  under 60 %) becomes its best, with one log line (`Choice::repair`). The coverage of every voice in every style is
  read with the packs (load, import, remove), never per draw. A style's texts name the preview's 8 corners tightest
  to fastest (`choices::Ladder`, `HP` read as Hairpin), grouped as Numbers (one word at most among the inner six, as Square or 90), Numbers and words, or Words;
  numbers in words count (French `un, deux`). `catalog` (Luppis's V3 list, 18 packs) names a folder's person and
  language, and lists each pack's calls as read from its downloads (13 packs; Czech, Paolo Lombardi, Hrenovalke and
  SpaCry unread): languages and people no source has are listed as "Not added yet", opening Get more with its packs
  first. A language pick takes the closest voice (`choices::closest`); switching re-reads only the chosen pack
  (`reselect_codriver`, 30 ms).
- The stage notes are automatic (user decision 2026-11-16, `codriver_packs::pick_notes`): with a custom voice, over
  every owned pack and the RSF MyPacenotes, the set covering the most stages (ties: owned pack, then name), in it the
  highest `_<n>` version,
  then owned over RSF, then the newest file; none: the stage's own notes. The range set is the plugin's `Rbr.ini`
  (else its first). `notes_pack`, `notes_set`, `my_pacenotes` and `codriver_ranges` are no longer read or saved.
  The summary ("On Tanner: <voice> calls LuppisV3 (182 notes)") shows under the voice.
- Dropping files works on X11, Windows and macOS only: winit 0.30 has no drag and drop on native Wayland, so there Import
  says "Add files or folders" and does not offer it (`content::drop::no_drop`; user decision 2026-11-17, over forcing XWayland).
- One Add for downloads (user decision 2026-11-16; `content/`): files dropped on the window, or "Choose files…"/"Choose
  folder…" on Import, are opened as a file tree (`content/source/`: folder, zip, 7z, split 7z, NSIS
  installer, plain file, tried in `SOURCES`) and each kind (`content/kind/`, one module each, one line in
  `content::KINDS`) says whether it is in it; added in one job with its result on Import (✔ where to find it, ⚠ why
  not; a toast on other pages). BTB stages (`track.ini`, `objectlist.ini`, `Objects.zip`, `Textures.zip`, several per archive) and classic
  stages (below) both go to `<files>/tracks/` through a hidden staging folder, never over an existing stage;
  co-drivers and pace notes through `codriver_packs::import` (a source holding several plugin installs, as Janne
  Laahanen's 42 call styles, imports each as its own pack `<source> - <install folder>`: 42 packs, 633 MB, 9.8 s
  from the folder; an archive is read once, 12.7 s from a solid 7z of it (one read per install took 8 minutes);
  more than 4 give one summary line, a failing install is a `Failed co-driver …` line and the rest still import).
  A solid 7z's entries are slices of one stream: `archive::extract_seven` reads through the ones it leaves out, or
  every later one fails its CRC (sevenz-rust2 0.24 does not skip them itself);
  NGP car pieces (physics, model and banks dropped together) as one `car_packs::Download`; NGP's package to
  `NGP 7.4.778/`; a disc image is offered for import on the Sources list; a car skin to its car (`content/kind/skin.rs`, below).
  Refused with the reason: non-NSIS installers, encrypted stages, a lone model or banks, anything else. The
  Downloads folder is not scanned (user, 2026-11-18): only what is dropped or chosen is added. Links: RSF's stage download, BTBfin, RBR Czech's
  stage list (its installers are read, never run).
- Classic stages (`content/kind/classic/`): RSF-shaped folders (`Tracks<id>.ini`) or loose `track-<n>_<L>.*` files
  with their `[Map<n>]` and weathers from the tree's inis or an installer's INI writes (empty-key writes, the
  installers' section deletes, ignored), several per source. Each is written once into
  `<files>/tracks/<number>-<name>/`, an RSF stage folder (`rsf::scan_maps`, listed by `Catalog::add_classic_stages`
  beside the BTB stages): renamed files, `Tracks<n>.ini` rebuilt (`Particles`, `SplashScreen` as
  `tracks\<folder>\…`, resolved from the player folder as RSF's are from its root), `TrackSettings<n>.ini` (own
  weathers, else a retail stage's of the same surface), the remap's `track-<n>_` and the `.rbz` entry names (raw
  copy), licence/readme and splash (Open licence in the notice). A variant missing a required file is left out and
  said. Own number kept when free, else the first free from 10 000 (RSF ids reach 1301, BTB's start at 1 000 000).
  Refused: RSF `01 a0` headers, a `Key` in `[Map<n>]`, a `.col` not `OC7R`, no complete variant, the same name and
  copied sizes again. Evidence: 120 RSF stage folders added with forced numbers list with their variants, weathers,
  surface, author and length, and load and drive 20 000 steps under `stage-sweep.sh` (24 match the originals' rows);
  RBR Czech installers: Peklo, Pribram (O variant left out) and Sturec added, Manukau refused as encrypted.
- NGP: only 7.4.778 is read (`notes/ngp.md`). Settings' "Download NGP 7.4.778…" keeps its `NGP.dll` and
  `physics.rbz` in `<files>/NGP 7.4.778/` and writes no game folder, RSF's 7.5.779 or a plain 1.02 alike; the
  Physics panel and the first start's last step offer it as optional, and with both NGP paths unset a kept copy is used
  (`ngp_install::KEPT`; user decision 2026-11-03); `--download-ngp` too. No player path writes an existing game or
  RSF folder (audit 2026-11-03; the DVD import writes only into `<files>/sources/`), and the Sources list says so; with no `HOME`/
  `APPDATA` the player's folder falls back to the launcher's own folder (`home::dir`).
- First start (user decision 2026-12-05, `welcome.rs`): three steps in the redesign's look, centred, no sidebar:
  1 Your files (the files' folder with Change…), 2 Richard Burns Rally, optional (the install found as the primary
  choice, then Add folder, the DVD image; `sources::ui::Panel`'s pieces; Continue without it), 3 Ready to drive
  (`Page::Welcome` on the form:
  Settings' `readiness_panel` plus a missing program, which no row covers; Start driving, or Finish later to
  Settings). While there is no car or no stage step 3 leads with the starter set, the Golf and the Playground
  (`catalogue::STARTER`, `Form::starter_ui`), in one download through the gallery's `get_packs`; a list that cannot be read
  has Try again. A saved list that does not load opens on step 2 with why. Get cars… stays on step 3; the cars offer
  and the gamepad's Controls offer wait until it is left. Shots: `first-start*.png`.
- Files' folder moved (issue #11, `data_folder.rs`): Settings' footer and the first start's page have Change… (not
  with `RERBR_HOME`, nor while a drive runs). The platform's folder keeps `location.txt` naming the new one
  (`rbr_btb::player::LOCATION`, read by every program through `player_folder`). A folder with ReRBR files is used as
  it is; an empty one gets the files, else its new `ReRBR` folder; one inside the files' folder is refused. The form
  is saved and dropped (its jobs stop), each entry is renamed, else copied with progress; `launcher-settings.ini` and
  `sources.ini` paths into the old folder follow (NGP paths, the imported disc); until `location.txt` is written a
  failure or Cancel puts it all back; `btb/`, `pad/`, `cache/`, `logs/`, `rerbr.log` stay and are removed (built
  again; prepared stages name their folder); the launcher starts again (`$APPIMAGE` on Linux). A moved folder that
  is not there at the start is not made anew: a page offers Try again, another folder or the default; the GUI-less
  flags fail. Evidence: `data_folder` tests (plan, path follow, move and back, cancelled copy), a cross-filesystem
  move to `/dev/shm` and back, `--screenshot` `data-folder-*.png`.
- Shell (user decision 2026-11-18, the redesign; `pages.rs`, `sidebar.rs`, `theme.rs`, `kit.rs`): a 220 px sidebar
  in place of the tab rows and the status bar. Drive (Rally, Circuit, Championship, School), Library
  (Cars and Stages with their counts, Co-drivers, Replays (user, 2026-11-18)), a status area, empty while all is well (a game folder that is
  gone, the readiness issue with its fix button, the status text, the update link, the packs' notices), then Import and Settings. Settings' General, Controls, Display, Graphics, HUD and Sound are a segmented
  control under the page title; the sidebar item opens the last of them (`Form::last_pages`, indexed by
  `pages::Section`). Car setup is in no group: `Form::open_setup` records the opener (`setup_from`) for its back
  link; the Cars inspector's Setups › Manage… opens it for that car (`Form::open_car_setup`, `setup_car`) without
  changing the Rally car (user, 2026-11-18). "Get more" is a modal (`Form::get_more`, `GetMore`, `get_page.rs`) over
  Cars (Get more cars… and Get more skins…: RBR Skins Center, user 2026-11-18), Stages or Co-drivers: gvrc.de's
  list (search, class, tick table of the cars not added: added ones are always hidden, no Select all shown,
  user 2026-11-18; `gvrc.rs`) or the sites' rows,
  each pointing to Import. A car download is polled in `Form::content_notice` (drawn every frame), not by the modal:
  closing the modal leaves a progress line above the page bottom and a toast with the result. Import (`import_page`:
  drop zone with Choose files… / Choose folder… and a line each for what it takes and the containers, Last import with an
  Open link per outcome, Clear, "What you can add" (`content::SUPPORTED`, `ARCHIVES`, `REFUSED`: a row for each kind in
  `KINDS`, so a new kind adds one), and the DiRT Rally card (`dirt_page.rs`, also the top row of Get more stages:
  `notes/dirt-rally.md` "Launcher import")) takes every drop; on another page the result is a toast (`Add::toast`, `kit::toast`) linking to Import. Open in
  Stages shows the stage in Library › Stages (`StagesPage::show_stage`); a disc opens Settings › General's Sources list offering its import.
  Geist and Geist Mono are bundled (rbr-render's `assets/fonts`, OFL, shared with the HUD and the menus), egui's fonts stay as fallbacks for
  ★ ⚠ ▼ ↵. Default window 1280×760.
- Window sizes (`responsive.rs`, 2026-12-02): the window's smallest size is 1024×640 (`MIN_WINDOW`, default 1280×760);
  the pages are made for that up to 2560×1440, nothing smaller or ultra-wide. Columns follow the width: `flow` puts as
  many scrolling columns of at least `COLUMN` (300) as fit, the groups in order (Rally and Circuit: 3 at 1280, 2 at
  1024), and goes last in a body; `stacks` is the two-pane version for pages with content below (Controls, Display, Graphics:
  side by side from 1280, stacked at 1024). Pages with panes of their own (Cars and Stages browsers, Times,
  Championship, Car setup) narrow or stack them below ~900 to 1000 points; the browsers' inspector is 380 from a 1000
  wide body and 0.36 of it below. `rerbr --screenshot DIR --screenshot-size WxH [--screenshot-only TEXT]` draws the
  pages at a size and prints `OVERFLOW N px in FILE` for content past the window edge, cut at a side or wider than its
  column; the Championship's sideways-scrolling itinerary strip is reported by design. No overflow line at 1024×640,
  1280×720, 1366×768 and 1920×1080 outside it (checked), then look at the pictures: the check does not see neighbours
  overlapping.
- Rally, Circuit, School (redesign, `drive_page.rs`, `circuit_page.rs`, `school_page.rs`): page header, a pinned footer
  (`Form::launch_footer`: summary, blocker with its fix, Stop while driving,
  Start with the Enter hint), and columns that scroll on their own (`split_columns`, whole points wide, `column`).
  The car and stage cards' pictures share the car's 16:9 shape (`preview::picture_height`; a stage's picture is
  cropped at its sides), so the cards line up (user, 2026-11-18). The
  group labels carry no links: a card opens its browser, the Weather segment goes back to the stage's own (user, 2026-11-18). RSF is named only where it tells something (the
  inspectors' Source, encrypted stages, RSF's settings and setups), not on cards, labels or the search hint (user,
  2026-11-18). Rally: Car (card, Gearbox,
  Setup with Edit…), Stage (card, Ghost, Car damage; no favourites' chips under the cards, user 2026-11-18), Conditions (Weather Stage's own / Custom, Sky look with Adjust…, Time of day with the sun arc, then Road and
  tyres). Circuit: Session (Length, Pace notes, Damage) and Conditions with Road and tyres folded into one row; the best lap
  panel keeps sectors and car. On the physical car (2026-12-23): Air temperature (`air_temp`; Auto is the
  stage's, `air.rs`, with the road's under it), the tyres by compound (`PhysicsProfile::tyre_label`) and Tyre warmers (`tyre_start`: Cold, 35 °C
  by default, hidden on snow). Rally and Circuit load the former `preheated` choice as 35 °C before Auto chooses a compound.
  A championship's stage card shows its air and road and picks its
  tyre by them (`tyre-catalogue.md` "Stage temperatures"). School: both courses in one list (grades as pips, double-click drives), the lesson's brief,
  cone guide, times and Car on the right. The browsers still draw in the old padding (`Form::browser_frame`).
- Settings and Co-drivers pages (2026-11-18, the redesign; `settings_page.rs`, `controls_page.rs`, `graphics_page.rs`,
  `codriver_page.rs`): grouped row panels (`kit::panel`, `Rows::row` / `switch_row`), two columns under the Settings
  tabs, each page scrolling (`kit::body`). General: status rows (✔, or ⚠ in the warning colour with its fix button) for
  cars, stages and wheel (named from `ControlsPage::pad_names`); the Experimental group is main's three switches
  (force feedback from the tyres, engine, brush tyre), each with its help and "What is this?" link; Advanced
  collapses; the files folder and its Open link are the pinned footer. Controls: every action a row ("Not set" + Bind,
  or the input as a button that rebinds, a live meter, Clear), gears each their own row, aids/head gasket/force
  feedback as switch rows. Display, Graphics and HUD are tabs of their own (user, 2026-12-28). Display
  (`display_page.rs`): the window, frame rate and HDR, then Camera on the left; Screen on the
  right, on the same page as the field of view slider its Manual hands over to. Graphics: Quality on the left; Rendering, what the
  presets leave alone (render scale, motion blur, upscaled textures), on the right. HUD (`hud_page.rs`): its parts, the FPS
  counter and the speed unit on the left, Pace notes on the right. The performance log is in General's Advanced. Sound, its own
  tab (user, 2026-12-28; `sound_page.rs`): the volumes on the left, speakers or headphones on the right.
  Co-drivers: voice (grouped by source) with Preview, Call ahead with −/+ (0.25 s) beside the 0.05–15 s drag value,
  the notes summary, installed packs with Remove, and the Get more modal link.
- Controls → Gamepad → Configure… opens stick steering (`controls_page/gamepad.rs`, `notes/steering-input.md`).
  The response plot shades both deadzones and follows the bound stick or a draggable manual input. Forward speed
  and slip are simulated. Steering feel picks Direct, Balanced or Smooth; Custom shows for the player's own values.
  Advanced settings (open from the start on Custom) add turn and return times, speed fade, the shared slip release
  angle and the available-lock chart. Leaving Controls closes the page. Only the steering settings are saved. Gamepad and Keyboard steering reset separately.
- Keyboard (2026-11-03, groups 2026-11-18): Ctrl+1..3 (Cmd on macOS) open the Drive, Library and Settings groups at
  the page each was left on, Ctrl+Tab / Ctrl+Page Down the group's next page, with Shift or Ctrl+Page Up the one
  before (`Page::shortcut`; nothing from Import or Car setup); Tab, Shift+Tab and the arrows move egui's focus, Enter or Space
  presses. The browser lists and the Replays list are one keyboard list each (rows are not Tab stops): the arrows,
  Page keys and Enter work while nothing else or the search box is focused, Esc on another control only leaves it
  (`browser::Keys::take`); under a modal the list has no keys, so Esc closes the modal (`browser::list_has_keys`). A dropdown closes on a keyboard pick and gives the focus back (`Form::ui`; egui closes
  them only on a click). Enter starts a drive only with nothing focused, else it presses the focused control.
- Errors and crashes (`crash.rs`, user decision 2026-11-03: every error, not only crashes): a drive's viewer and
  `rbr-standalone` write `<files>/logs/drive-<ns>.log` (last 10 kept), copied to the launcher's stderr; the viewer
  gets `RUST_BACKTRACE=1`. A viewer exit other than success (not after Stop), drive or replay, opens a panel with the
  log's end, "Report on GitHub…" (the bug form filled in through its link: `title`, `what`, `version`; nothing sent),
  Copy report and the log folder. A launcher panic is written to `logs/launcher-crash.log` and shown at the next
  start. The system clipboard is egui-winit's `clipboard` feature (smithay-clipboard on Wayland, arboard elsewhere;
  arboard brings the `image` crate, egui-winit asks for its image support); before 2026-11-03 paste from other
  programs did not work.
- Idle and while the viewer runs (2026-11-05): the joysticks are looked for every 2 s in one context
  (`Joysticks::rescan`: their ids, and they are opened again only when those changed). From the viewer's start to
  its exit the launcher's joysticks are closed (2026-11-16, issue #7: Windows' DirectInput gives a force-feedback wheel
  to one exclusive open, `ngp.md` "Windows"), and opened again by the next rescan. While the viewer runs the
  launcher draws only at 4 Hz (`POLL`: its exit), with no rescan and the car turntable still; otherwise the Drive
  page's turntable redraws at 10 Hz (one turn in 6 s; 20 Hz cost about 6% of a core).
- Joysticks off Linux (2026-11-12, issue #6; not run on macOS or Windows, the library type-checks for Windows): SDL3's
  joysticks (`devices::sdl`, `rbr_input::sdl`) in place of gilrs-core, whose macOS layer found no DualSense on macOS
  27, wired or over Bluetooth (cause not found; it drops a device without a word when a property read fails). The
  axes and buttons are SDL's, in its order, the hats left out as on Linux; polled, SDL's events off. Bindings saved
  on macOS or Windows before name gilrs's axes and buttons and are set again. On Linux the same code reads what
  evdev reads: the devices' ids, the axis and button counts, the buttons and every moved axis's value (the ignored
  test `sdl_reads_what_evdev_reads`: a G923, a T500 RS shifter, a uinput Xbox 360 pad; an axis not moved since the
  open reads SDL's 0 there, and SDL names the pads it knows itself). macOS: SDL's IOKit driver hears of devices
  plugged in on the thread that first started its joysticks, so the viewer opens the menus' gamepads on the main
  thread before the wheel and the input thread. The viewer looks for a bound joystick missing at the open every
  second and opens everything again in the same context when it shows up (`Input::find_missing`).
- The menus' gamepad (`rbr_input::gamepads`, 2026-11-12): SDL3's gamepads on every platform in place of gilrs: the
  d-pad, South and East of each, polled once a frame (18 µs on Linux), a held d-pad repeating after 400 ms every
  80 ms (a uinput pad: Down at the press and again from 400 ms, Select and Back once a press).
- The menus from the wheel (`Input::menu`, `nav::Held`, 2026-12-25): the d-pad of any device that is no gamepad, gear up
  selects and gear down goes back, whatever they are bound to; the menus' second hint line says so when both are bound and
  there is a d-pad. A paddle held into a menu selects nothing, one pressed in it changes no gear, and for 1 s after a menu that
  came up by itself (results, a lost device) they do nothing. A d-pad that reports as buttons moves nothing. Tried in the
  viewer with a uinput wheel and an Xbox 360 pad.
- Update check (`update.rs`, 2026-11-05): one request at the window's start to the GitHub releases API (published
  releases only; `release.yml` makes drafts), the highest `v*` tag above `CARGO_PKG_VERSION` (semver order). Its
  release notes open in a popup once per start (2026-12-11), drawn from a small Markdown subset (headings,
  paragraphs, items, table rows; bold, code, links), with Download opening its page; the sidebar's status area keeps
  a link that reopens it. No setting; a failed check shows nothing.
- Update install (`update/install.rs`; Windows 2026-12-25, Linux 2026-12-31, macOS later): Update and restart in the popup
  downloads the release's zip (in parts, a stopped one goes on), unpacks it beside the programs in `.update/new`, moves
  the old files to `.update/old`, puts the new ones in and starts the new launcher, whose start removes `.update`.
  Windows lets a running program's file be renamed, not written over. A failed or cut-short swap puts the old files
  back. Only files of the zip are touched. It is offered when the release has an `update.txt` signed with the pack
  list's key (`scripts/sign-release.sh`; the key is not in CI, so a GitHub account alone cannot ship a program), the
  build is `package.sh`'s (`RERBR_PACKAGE`) and its folder can be written to; not while a drive or an import runs.
  On Linux the release's AppImage is downloaded whole into `.rerbr-update` beside the running one and renamed over it
  (`$APPIMAGE`, only when the launcher runs from inside it); the name stays, for the player's shortcuts, so it can name an
  older version. One started with `--appimage-extract-and-run` (no FUSE) is started with it again: the runtime does not
  pass the flag on. No zsync in the launcher: of alpha.12.1's 74.9 MB it reuses 26% from alpha.12 and 12% from alpha.11.
  Open: a real update on Windows. So far it is type-checked for Windows from Linux; one unit test, on a running
  program, runs only on Windows (CI).
- Stage pictures (Drive page, viewer loading screen; `rbr_render::stage_picture`, 2026-11-03): retail stages show
  the menu bank's (all 384 x 184); community stages show `rsfdata/images/stage_images/<id>.png` (what the RallySimFans menus show,
  1024 x 768), else their `<id>-*.dds` loading poster, the middle of either cropped to 384:184 so both kinds look
  alike. Three of RSF's 658 (588, 629, 630) are JPEGs named `.png` and show the poster (no JPEG decoder).
- BTB stages (`btb.rs`, `notes/btb.md` "Playing"): the RSF install's `RX_CONTENT/Tracks` folders are listed with its stages (number = RSF id, else a synthetic one), Start builds the stage's files into `<files>/btb/<folder>/`; its weathers are map 41's rows under its number (`Season::of_btb`), its records and ghosts are kept under that number.
- Stage browser: “Newest” sorts by map number, highest first (RSF numbers maps as it adds them); no hand-kept
  release dates (user decision 2026-11-03).
- Added cars (gvrc.de packs in the player's `cars/`, listed in `cars/cars.ini`) keep their group and drive
  train from the list's `cat`/`trans` (`RallyN` as `Rally N`, bare `A5`..`A8` as `Group A5`..;
  `car_packs::backfill`), so the browser classes and drive-filters them like the other pack cars.
- Spec cars (ours, `<player>/vehicles/<id>/`, `catalog::add_vehicles`; the folder is defined in `docs/cars.md`): one folder per car, scanned like the
  player's `tracks/` (no index file): `car.json` (the car spec: name, optional group/year, drive from
  `driveline.layout`, an `ngp` namespace required to start), exactly one model `Cars/<model>/<file>.sgc` (none:
  the retail stand-in; more: unavailable with the reason), at most one `AudioFMOD/<bank>.bank`, skins in the
  model's folder. Key `spec-<id>`; started as `--car-spec <folder>/car.json --car-model PATH [--car-bank PATH]
  [--car-key spec-<id>]` plus `--car-year` to the viewer and `--car-group`/`--car-year` under experimental
  physics, as pack cars; best ghosts and the slot-5 saves are shared per class as pack cars' are. Removal
  deletes the folder, and only a folder directly in `vehicles/`. Not yet: the setup editor (defaults and
  ranges; a car's saved setups in `setups/<id>/` still drive with it), championship pools (pace and repair
  read a pack's files), Add/Import of a lone `.json`. A spec car without a bank plays the default engine bank
  from its core (`EngineParams::for_spec`: `engine.idle_rpm`, `rev_limit_rpm`, `turbo`, the name, group and year for
  the cylinders, `notes/sound.md`). Favourites, recent picks and
  `[launcher] car=` are by name, so two library cars of one name (a pack car and its spec) are ambiguous there.
- Our own cars are packs (`official/`, `docs/packs.md`); the launcher holds none. A pack's `car.json` is our core alone, so on
  the form's load a car that ReRBR installed and that has no `ngp` namespace gets its `ngp.json` laid over the nearest
  (`ngp_fill.rs`, `notes/ngp-fill.md`; packs loaded only then) of the NGP packs the catalog lists plus `<player>/cars/rsfdata/cars` (the
  AC and DiRT Rally imports dropped), the core kept; without the file or with no packs it stays as it is and the car lists with
  the missing namespace's reason. `--list`, `--command` and `--screenshot` (`Start::read_only`) fill nothing.
- Copies of the cars earlier versions had built in: `vehicles/<id>/` with a `builtin-version` file (`official::COPY_STAMP`). They
  drive as they are, as version 0 of the pack of that id, so the catalogue's pack is an update; the first load with that pack
  installed removes the copy (`official::drop_replaced_copies`), never a folder without the file.
- gvrc.de's list (6.175) gives 102 NGP cars, all 22 classes, ~1.5 GiB; all 102 add with their own model and drive
  headless (20000 steps on track-10_O) from retail data and gvrc's NGP alone, no RSF (2026-11-07). A physics zip's
  pack is the folder holding `common.lsp`; folders beside it are dropped (the Fiesta Rally2 and i20 N Rally2 zips
  carry a stray `<pack> - rev1/`). The original eight (`cat=Original`) are the 2004 retail physics, not NGP's.
- Stage and car pickers retain collection, search, filters, sort, highlight and scroll on reopening and restart
  (`[stage_browser]` / `[car_browser]` in the player's settings, `browser_state`); highlights use map numbers
  and car names across rescans; Favourites shortcuts still open that collection explicitly (2026-11-01).
- Library layout (redesign, 2026-11-18; `browser.rs`): Cars, Stages and Replays are one pattern: `kit::page_header` (count subtitle;
  Random, Get more…), one filter bar (search, the scope segments All / Favourites / Recent / Circuits /
  Cannot start (no "Added by you": user, 2026-11-18; an older save's `added` opens on All), shown only when they have rows, then class, drive, source, sort for cars and surface, country, length,
  source, sort for stages; they wrap to a second row under ~1100 px), the list (header row, 33 px rows, a hint bar of the keys that work)
  and a 380 px inspector (`browser::inspector`: scrolling facts, pinned Favourite and primary button). A BTB stage is
  marked in the inspector's Source only, not in the list, and not called experimental there (user, 2026-11-18). The class and
  country are filters beside the scope (`Filter::class`, `Filter::country`, saved as `class` in `browser_state`); an older
  save's `class:`/`country:` collection restores as the filter. Source is a filter beside them in both browsers (one
  `Source` enum each, saved as `source`; "All sources", then only the sources with rows, each with its startable
  count): stages RBR 1.02, RallySimFans, RallySimFans · BTB, Added by you (an added BTB stage too), the Assetto
  Corsa, Assetto Corsa Rally and DiRT Rally imports; cars RBR 1.02, RallySimFans, Added by you. The inspector's Source is the same label
  (an import keeps whose game it was converted from: "Added by you · Assetto Corsa import"); a search keeps the
  source the way it keeps the surface (2026-12-02). The pickers (Drive, Circuit, Championship) are the same
  browsers with Back, "Choose car/stage" and no Remove. Replays: rows of stage, time, car, conditions, age; the inspector
  has Stage time, Conditions, Recorded (with the stage start), Penalties, Camera (cockpit, bonnet, bumper, chase), Watch, Delete (asks),
  and the export with its MP4 filename.
- Content > Stages (`stages_page.rs`): the stage browser as a page (`StageBrowser::start_page`: no Back or Random, Esc
  does nothing) over every map, circuits too, with the collection "Circuits"; the subtitle counts what's added (folders in
  `<files>/tracks/`); the detail has kind, folder (Open folder), weathers and a circuit's best lap (rally records are in the
  game's saves, not shown). "Drive this stage" sets the Rally (or Circuit) stage and opens that page. Remove… deletes
  only a folder directly in `tracks/` (`remove_added`), then drops the map and relists; records (`lap-records.ini`,
  `GhostCars/*_<map>.ghc`, saves) stay. With the textures upscaled, a BTB stage over the upscaler's budget says
  "Textures: kept as they are: too large to upscale (N GB)" (`stages_page::Sizes`, renderer note).
- Car skins (`car_skins.rs`, 2026-11-17): the Skin box and Import skin… sit under the turntable on Content > Cars and
  in the car picker's detail panel. A skin is a folder
  of files over the model folder's by path (`textures/*.dds`, shader settings: `Data::with_skin(model, dir)`, retail cars
  too). Listed: the player's `skins/<car key>/<skin>/` (imported) and a community car's own `Cars/<model>/skins/*`
  (RSF's, read only); none for a stand-in model. The pick is ours, per car key (`car_skins = key:skin|...`, `none` =
  the model's own textures); unset leaves RSF's `.rsfconfig` selection (never written) and retail's own textures. A model with
  `skins/stock/` lists its own textures as "Heritage" and that skin as "Stock" (`docs/cars.md`), others as "Default" and
  "Original textures". It goes
  to the viewer as `--car-skin DIR|none` (`car_pack::Flags::skin`, wins over `.rsfconfig`; not to `rbr-standalone`) and to
  the turntable preview. Import takes a `.zip`, `.7z` or folder (RBR Skins Center's, RSF's exports; the Add's sources):
  each shallowest folder holding `textures/` becomes a skin, named for the archive (several in one archive: for their
  folders); same name replaces. The Add (2026-11-18, user decision) takes a skin too, when no other kind does (a model
  archive and stages hold textures): its car is the one whose model folder its path names (`Cars/<model>/`), else the
  one whose model `Textures` share the most `.dds` names with it (at least half; names are model-prefixed: Fiesta
  Rally3's `Zasada_Rally3` goes to the Rally3, not the Rally3 Evo), into every car of that model; several models or
  none: the notice's Open Cars, for the car's own Import skin…. The skin added is chosen, and Open shows its car.
  Checked with a channel-swapped retail ZR skin (picker, preview, `viewer --screenshot`) and RSF's Fiesta Rally3
  `Zasada_Rally3`; no real Skins Center archive yet (links are Mega/Drive, not fetchable here).
  The cars added from gvrc.de keep their model in the files folder's `Cars/<model>/`; of 99 only one has a `skins/`
  folder (a stray `.rar`, no skin folder), so they offer imported skins only.
- Lamp pod (`car_skins.rs`, 2026-12-25): a row under Skin, At dusk, Always or Never, for a car whose model has an
  extra-lights option (`rsf::night_options`). One choice for all cars (`light_pod = auto|on|off`), to the viewer as
  `--light-pod` when not `auto`. The turntable shows the model as installed.
- Setups (`setup_page`, 2026-12-21). Rally, Circuit and Cars → Manage use the selected car spec. The stage's
  spec choice is shared between physics models. The named setup is remembered per car, spec and model
  (`[setup]` for NGP, `[setup_physical]` for Physical, `<surface> <car> = <name>`). Each model lists only its own setups (user decision 2026-12-22): Physical ours in `.json`,
  NGP the `.lsp` ones; an NGP setup picked on Physical before reads as the default. Picks from other specs use `<surface>/<name>` and apply their values
  over the selected spec.
  Only the editor's own files on this spec allow overwrite and deletion. Save as… creates and selects a copy.
  Drafts stay in memory across switches for the session. Start uses the saved values. A failed read shows
  the default with a warning (`setup_page::tests`, `settings::tests`). A spec car (`vehicles/<id>/car.json`) has the page too: its defaults and ranges are the files of its `ngp` namespace (`setup_page::spec_setup`, through `rbr_ngp_car::export`), its setups are `setups/<vehicles folder>/`, and `--setup` takes them as a pack car's; a spec car with no namespace (our Golf as published) has no NGP setup page: its Physical page lists the spec's own `setup` ranges (`setup_page::physical`), and the catalogue lists it with `Car::no_ngp` (listed by `catalog::ngp_offered`), which every profile but the physical car refuses before the start (`PhysicsProfile::refusal`; on the Drive page's blocker, the circuit, school and championship starts alike). Ours, every car: `<files>/setups/<car>/<surface>_<name>.lsp`
  (`<car>`: the pack's folder name, a retail car's physics folder such as `c_xsara`; user decision 2026-11-04), RSF's
  naming, so a file copies into the install's `SavedGames/<pack>/` as it is. Read only: a pack car's install `SavedGames/<pack>/`
  and `rsfdata/setups/<pack>/` (RSF's `<id>_d_<surface>.lsp` copies of the defaults skipped; RSF install 2026-11-04:
  85 shipped, 214 saved files, none named otherwise). The 1.02 install's `Physics/<car>/Setups/` are not read (1.02's
  car ranges, not NGP's; user decision 2026-11-04).
  The older `[launcher] setup` (one name for every car) is no longer read. No save slots (user decision
  2026-11-04). Earlier versions' files are listed read only: a pack car's `<files>/SavedGames/<pack>/`, the
  `Physics/<key>/Setups/` of `Car::setup_keys` (its key, an RSF car's `rsf-<id>`, then 5; a retail car its number's), and their slot files
  `SavedGames/<key>slot<n>_*.lsp`. The championship's setup row before a stage is default, current or a saved setup (`SeasonSetup::Saved`).
- Car setup page on the Physical profile (`setup_page/physical.rs`, 2026-12-18, ours; the NGP and experimental profiles keep
  the page below): the car's adjustable values by core path, in groups (Springs, Dampers, Anti-roll bars, Ride height,
  Alignment, Tyres, Brakes, Differentials, Steering and gearing), a row each with −, the number, + and, where it differs, the
  default and ↺. The section list counts differences from the default, with Changes showing just those rows.
  Test drive (both editors, `Form::test_drive`) drives the values as edited, saved or not, on the installed Playground
  (the pack `playground`'s stage, else a free roam stage named so, a local build; none: the button is off and says
  where to get it), good weather, on the spec being edited, and leaves the selected stage, car and setup as they are.
  Narrow windows use a section menu and collapsible figures. Both editors use `setup_page/header.rs` for the
  picker, Save, Save as…, Revert, Reset to default and Delete. A spec's setups beside its `default-<surface>` ones (the
  `Circuit` of our cars) are listed first, read-only (`Source::Car`), on this page's profile only; the
  player's setup of the same name takes the place of one. The values are the spec's own `setup` ranges, else its namespace's import's (`rbr_ngp_car::import` of `export`), the core paths
  only (an `ngp:` key is not shown), the value shown the resolved car's (core, surface variant, default setup; [starting pressures](../docs/physical-reference.md#what-each-setup-key-does)
  in kPa use the same conversion for older setups as the drive). For other fields a range widens to hold
  the default, a default far outside (past half the range) has no row, a range
  with no room for a step has none (a fixed steering lock). The Ride height group's rows are the corners' spring free length
  (`corners.<w>.spring_free_strut_length`, labelled so), not the core's `platform_height`: the build takes the platform as part
  of the strut's rest length, so +10 mm of it alone sinks the car (Golf CG 532 -> 521 mm; the Fiesta's old platform row was
  backwards too), while +10 mm of free length raises it (Golf +10.7 mm, Fiesta +10.2 mm, the strut's ratio and the tyre's
  give; a test); NGP's own platform step also moves the free length and re-derives the init pose, which a core path edit
  can't. Its range is the namespace's platform range's extent about the platform's default (the Fiesta 0 to +35 mm), else the
  default ±25 mm in 1 mm steps (G, as camber and toe; the Golf, whose platform datum 0 is outside the pack's 25 to 50 mm). A
  spec's setup param may list discrete `values` (`SetupParam.values`, filled by `rbr-ngp-car` from the rows
  `FinalDriveOptionsMin..Max` x `DropGearOptionsMin..Max` select, per surface where the options file differs): the page shows
  it as a choice (−/+ step through the list, the car's own value among them, a set within 0.5 % of it standing for it (G); one
  set is no row): the final drive (90 of the 102 RSF packs offer 2 to 3 sets; the Fiesta Rally2 one, so no row; our
  cars' lists are their own, and NGP's page offers two or three of them, `ngp-fill.md`). A spec with no list has
  no final drive row. `meta` is the table that names a path (group, label, unit, scale):
  springs and bars N/mm, dampers N s/mm, ride heights mm, camber and toe degrees, pressures kPa, brake pressure bar, a front
  brake share %, diffs N m and %, steering wheel lock degrees; an unknown path shows raw in SI. Left and right are separate.
  A core that states camber or toe as an axle's degrees (the Golf) lists those fields (camber ±half the garage's range, at
  most 5°; toe ±1.5°, step 0.05° (G)), a core that states its brakes by total torque and front share lists the share (±10 points
  (G)) in place of the line pressures. Saving writes `setups/<car>/<surface>_<name>.json` (`rbr_car_spec::car::Setup`); Start
  writes the setup it drives with to `setup-current.json` and passes `--setup`. `--screenshot` writes `setup-physical.png` and `setup-physical-changed.png`.
  A right column, "Car figures" (`setup_page/figures.rs`, Physical page only), shows the default setup's figures beside
  the edited one's, differences orange: front and rear ride frequency, front roll stiffness share, CG height, static
  stability factor; the set brake front share against the ideal at 0.6, 0.8 and 1.0 g and "rear locks first above X g"
  (`Figures::rear_locks_first_above_g`, "any braking" where the set share is under the static weight share); the speed at
  the limiter per gear, km/h. Above them the wheels as they stand at rest (`charts::stance`: camber to the road from
  behind, drawn 4x, toe from above, 20x, the default outlined), and caster, kingpin angle, trail and the bump and droop
  travel left as rows (`Figures::wheels`). The camber and toe rows hold at the linkage's reference pose, so the car at
  rest differs (Golf on tarmac, front -1.75 set: -2.54 at rest, 21 mm into the travel). They are `rerbr_car_physics::figures::of_spec` of the spec with the edited setup laid over it
  (`with_spec_setup`), built as the drive builds it (catalogue tyres by `catalogue::sized`, shared with `rbr-standalone`'s
  `catalogue_tyres`, the surface's default tyre kind, the realistic engine), on a thread, only when the edited setup
  changes (the newest after the one running); a failure shows "No figures: <reason>", a panic is caught. A compute takes
  0.05 s on the Golf spec and 2.2 s on the Fiesta pack the first time: the cost is the `realistic` engine's calibration
  (`rbr_engine::calibrate`, 3.8 million engine steps on a turbo, 0.2 million on the Golf; the car's own build is 3 ms and the
  settle ~10 ms). The calibration is a pure function of the engine's params, so it is kept per process
  (`realistic::calibrated`) and later builds of the car (the edited setup's, the closeness tests' scenarios) take it
  (6 ms); `notes/engine-model.md`.
- The NGP editor (`setup_page/`) has three columns below the shared header. Left (240): a small overview of the car from above (`board::overview`, parts pick the
  area; bar weight = anti-roll stiffness, diff fill = locking torque, disc glow = brake share, outlined orange where
  their own values differ) over the category list (`board::list`: name, leading values, count badge, tooltip on what
  the values mean). Centre: the selected area's editor, scrolling. Right (260): "Compared with" (default, as opened or
  a saved setup; `Compare`) and the lines that differ from it, each with ↺ and a click to jump to its area (an axle
  changed alike is one line, a diff map one line). Each track carries the comparison's tick and the stretch to it, the
  number its signed difference, an area's "Reset to compared" takes all of it back (`values.rs`, a `Field` table
  per car: spec, range, the wheel's pair). Per-wheel areas edit an axle's two wheels together while they agree (a
  difference always shows both). Diagrams per area (`charts.rs`): spring coil-overs and their front share, the dampers'
  force over wheel speed, each wheel's lean from the front, brake and anti-roll balance bars, the diff maps' lock curves
  dragged by the game's steps. Hints under each value are general rules of thumb, except the handbrake release and
  left-foot threshold, which say what `rbr_physics::vcu::locks` does. `--screenshot` also writes
  `setup-changed-<n>.png` with some values stepped.
- The setup page's hints against the physics (2026-11-12; the code, and the i20 on the pads with one value changed,
  `notes/tyre-evidence.md` "Setup's reach"). Camber: the value is the axle's tilt on its strut and runs against the camber
  (a degree more of it leans the top 0.96-1.16° further in; the i20, Fiesta Rally2, quattro A2, Escort Mk II and the
  slot cars 0 and 5 alike), so the hint says so and the diagram draws each wheel's lean against the compared setup's
  upright outline: the camber itself needs the strut's lean at the ride height, which the launcher does not have.
  Pressure: NGP's factor scales the tyre's stiffness, and 1.8-2.6 bar move the limits 1.1 % at most, so the hint no
  longer promises grip on loose ground. Ride height: +10 mm of spring length or platform lift the car about 10 mm, the
  helper's length 0.4 mm per mm (closed at rest: its rate at 5 or 20 N/mm gives one height), and the helper's two hints
  are apart. Brakes: 55-70 % of front share move the i20's slide under braking by under 1° while its centre diff locks
  under braking, which the hint adds. Roll bars: the hints hold on the steady circle (sideslip at the limit 13.1° to
  10.7° with the front bar doubled, 13.5° with the rear's) and turn round under braking in the turn (33° and 15° against
  24°), so they say "in a steady corner". The fast bump takes over past its speed and never at 0, the helper works under
  its closing force, the centre opens at the handbrake's release (`spring_damper::step`, `vcu::locks`). Not checked: the
  diffs' "less turn-in" (mixed under braking), the response claims, the top mount (the i20's front: 0.17° more camber a
  slot).
- Car keys (2026-11-07): a pack car's key (camera nudges, `[ffb_cars]`, `--car-key`, championship entries) is
  `catalog::pack_key`, `pack-` and its pack folder's letters and digits without RSF's `_ngp<N>`, so RSF's and the
  added copy of a car are one key (all 102 of gvrc.de's list match RSF's packs this way). Before, it was
  `rsf-<number>`: RSF's car number, or the added cars' own count, which collided with RSF's (13 cars here).
  `Catalog::renamed` maps the old keys (RSF numbers first, an added count only where RSF has no such number); the
  settings' sections move at load and at each save, a continued championship's car keys at its load. A car both
  sources have stays listed twice (user decision 2026-11-07), one model of a championship field
  (`class_cars`); the detail panel's Source row says which copy it is.
- Force feedback (2026-11-08): the Controls page says what Strength does ("how heavy the wheel feels, for every
  car"), the global row reads "Sensitivity for cars without their own", and a listed car's sensitivity says on hover
  how often the wheel maxed out at it over the car's tracked load on that surface (60 s or more, `[ffb_load]`,
  `ngp.md` "Force feedback"), with a caption to adjust in the pause menu while driving. The strength is written to the
  file on change; the save carries `[ffb] strength`, `[ffb_cars]` and `[ffb_load]` over from the file, and the form
  reloads them when the viewer exits. `--ffb-sensitivity` is unchanged. Smoothing (2026-11-12; off, or 1-10 ms,
  `ngp.md` "Force feedback") sits next to the strength and is written and carried over the same way (the linearity
  control went 2026-11-13: it follows the force-feedback model, `ngp.md` "Linearity"). Device (2026-11-12; `[ffb] device`,
  `ffb::devices`): "first found" (the first with a constant force) or one of SDL's haptic devices by name, listed
  unopened when the list is opened (SDL's init takes 0.11 s with a G923, so not on the page's rescan); one without a
  constant force is listed too, each name once (2026-11-17). Not checked by a click: the page's capture draws the list
  closed. Under it (2026-11-17, issue #7): "Last drive: on NAME", or "Last drive: no force feedback. If your wheel is
  listed more than once in Device, pick another of its entries." with the reason on hover, from the newest drive log
  with `ffb::LOG_ON`/`LOG_OFF` (read at the form's load and after each drive). The viewer tries every device a choice
  fits until one takes the force (`ngp.md` "Windows").
- Steering rotation (2026-11-24, `controls_page::rotation_ui`; `ngp.md` "Soft lock"): "Steering rotation" (Wheel as
  it is / Same for every car / Each car's own, up to + degrees) and "Lock stop" (Wheel stops itself / Soft lock + "wheel set to"
  degrees), written to the wheel's `range` when a choice settles (the wheel's own rotation when given, else the
  rotation). Under them the wheels set and a line for the car selected, from `Options::rotation_for` and
  `SoftLock::new` as the drive takes them: "NAME: car lock X°. Full lock at Y°, true to the car / steering N× quicker
  / slower than the real car." then "Soft lock at Z° each way.", "Full lock at your wheel's end." or "The wheel stops
  there (as far as it turns)." Checked in the page's capture (`--screenshot`, Wheel stops itself, per car up to 900).
- The pause menu's Force feedback page (`hud::ffb_page`, with a wheel, once FFB1 says the surface): Sensitivity (the
  car's percentage), "Use suggested (X %)" (sets Sensitivity on the player's select; shown with 60 s of load and a
  suggestion other than the sensitivity; "the most" at 500 %), Strength (every car, 0-100 % by 5, live through
  `Wheel::set_strength`, `[ffb] strength`), Smoothing (every car, off to 10 ms by 2, live through
  `Wheel::set_smoothing`, `[ffb] smoothing`), the force model (2026-11-23, `ffb::Model`: on NGP's car Force "NGP 7" /
  "From the tyres" (each car's own levers), and with the tyres' Road texture off / on; on the physical car, whose force
  is no choice and so not shown (user, 2026-12-28), none; the launcher shows the same by the
  chosen car model; Left/Right switch; `[ffb] tyres`, `surface`, the launcher's Experimental switches, re-read after the
  drive with the strength and smoothing; the viewer sends realtime FORCE with the bits, the standalone takes it in
  the clock or replay loop before the next frame, `Live::set_ffb_model`, with the command's texture weight or 1, and logs it; the wheel's linearity follows, `Wheel::set_linearity`), "Use the global sensitivity"
  (the car's own dropped)
  and Back, with a line saying what the selected row does. Under them a 420×110 graph: the force at the percentage
  and the model's linearity (wheel force over steering load), the car's stored load on the surface plus this drive's as bars (square-root heights), the
  maxed-out region (force > 95 %) shaded. Then one status line (`load::advice`, in order: under 20 s drive more;
  maxed out 5 % or more, raise to the suggestion; below 0.7× it, raise (the usual cornering sits high in the range);
  above 1.4× it, lower or raise Strength; else good: the usual cornering at 0.53-0.78 of the force) and a
  guide: set Strength once, then Sensitivity per car until the wheel rarely maxes out. Nothing changes without the
  player. `viewer --screenshot --pause-menu uuue` draws it (no wheel needed).
- Install findings are dated data, not code: RSF install (2026-10-29, 525 stage folders) resolves LuppisV3 on 511
  stages (477 as the newest-file rule did, 33 where a newer `_default` won, 15 `_default`-only keeping their own
  notes, one stray file); the note-set rule itself is `codriver_packs::set_files`.
- The launcher appends display options before the first `--live`. `rbr_recording::replay::DriveArgs` splits there for playback, the replay list and times, keeping the stepping process’s own `--live` in its command.
- Replays (ours): every live start records one (`--save-replay <files>/replays/<nanoseconds>-<stage>.rrp`,
  full history kept; `viewer --replay FILE [ARGS...]` watches it again). The file holds the viewer arguments that
  drove and the stepping process's frame log (`rbr_recording::replay`); watching runs the drive's frames again
  from its last start, so a replay needs the same install, setup and profile, else it stops with a digest error.
  A finished run is a replay of its own: a restart after the finish goes on in a new one of the same name with its own
  start (`replay::start_next`, made by the viewer and named to the stepping process in RESTART's number), and keeps the
  best ghost and the result first (`keep_finished_run`); a restart before the finish starts the same replay over.
  The setup is kept beside the replay (`.rrp.setup`, copied by `rbr-standalone --replay-out` from its `--setup`,
  read by `--replay` in its place): the header's `--setup` is the launcher's `setup-current.lsp`, which the next
  drive overwrites, so five of seven drives of 2026-11-15 differed at frame 0 until their setups were rebuilt.
  Replays from before have no copy and run on `--setup`'s file. A rally car's starting damage is kept likewise
  (`.rrp.damage`, from `--damage-in`, whose file the next stage overwrites). The physics is kept beside it too (`.rrp.physics`,
  `profile@version`, written by `--replay-out`): `--replay` refuses another version, a patch included, and the
  Replays and Times pages disable Watch and Export for it. Replays from before have none and count as their
  profile's from before versioning (`replay::drove`): NGP's play, ReRBR ones do not (2026-12-11, user).
  What the drive's stage and car files held is kept as well (`.rrp.fingerprint`, a `stage` and a `car` SHA-256;
  `rbr-standalone`'s `fingerprint`): the stage's six files the physics reads (`col`, `dls`, `fnc`, `lbs`, `mat`, `trk`); the car's
  `car.json`, its pack's `.lsp` files or its slot's folder in `physics.rbz`, with its `.sgc` model, and for NGP the archive's
  `physics.lsp` and `tyres.lsp`. Folders and file names do not count, nor pictures and sounds. A replay on other files is played
  all the same, since a model or a comment can change without the drive changing, but when a frame differs the error names
  the files that changed. Costs 0.13 s of the start on the largest stage installed (183 MB).
  While watching there is no device input, pause menu or ghost saving: P or Space pauses, R starts over, the
  camera key cycles the views, V resets the mouse look, Esc closes. A replay screenshot (`--screenshot PNG
  --at N`) draws the Nth answer headless, the way a live screenshot draws the Nth payload: the replay
  runs back to back (`--replay-pace free`), not in lockstep (`--frames -` takes no `--replay` beside it);
  `--at-drive` takes no `--replay`. `rbr-standalone --live ... --replay F --replay-pace free --replay-trace OUT`
  writes each stepped frame's car and tyres as text (research, read-only; `replay_trace.rs`; with `--tyre-probe F
  [--tyre-probe-every N]` the tyre frames as the autopilot's probe, `harness/replay_gg.py`).
- Championship layout (redesign, 2026-11-18): one setup screen (presets list left, the builder's Event / Rules / Length panels right,
  the itinerary editor in a collapsible section, a saved championship as a Continue bar with Abandon… behind a confirmation, the live
  summary and Start with its blocking reason in the pinned footer; no separate builder view, the first preset is selected on open).
  A championship under way: header (back link, rally, step, place), a scrolling itinerary strip (tiles per stage and service, your
  place per stage, click a driven stage for its times), the step's card left (next stage with Position, Start order, Tyres, Setup
  and Edit… only where a choice is allowed; welcome; service park; Super Rally restart; rally result; championship result),
  bulletins and calendar under it, the standings right with an Overall / stage-times toggle (`table.rs`, scrolling) and the season
  points; the step's primary button is the footer's (Drive disabled with the reason when the launch is blocked, the stage is driven
  or the physics is experimental, which refuses championship stages).
- Championship tab (`championship_page/`, on `rbr_season::event::Event`; 2026-11-05): the one mode of the tab; the classic 1.02 season
  page (`rally_page`) is gone from the launcher, and its saves in `SavedGames/pf<profile>.rbr` and the settings'
  `championship_*` keys and `[season]` section are no longer read (the files are left alone; the settings file drops the
  keys at its next save). The tab opens on the preset cards (Quick rally, Rally weekend, Short championship, Season; no Random, user 2026-11-18; the builder sets rallies, legs and stages), Continue first when
  `SavedGames/championship-<profile>.txt` exists (carried damage in `.dmg`, the service's late penalty, the tyre and its wear in `.ini`:
  `Event` keeps neither). A preset opens the builder (car through the car browser, `Target::Championship`, defaulting to the
  Drive page's; class = the car's group, only that class's cars fill the field, Field cars leaving models out; length, surface, time of day,
  weather, damage, skill level, team, difficulty Gentle/Club/National/Pro, adaptive, field, seed) beside a live summary
  and Start, the itinerary below (`plan`): the seed's plan, drawn again as the settings change, editable (change a
  stage through the stage browser, `StageBrowser::target` `Championship`, move, remove, add stages, legs and rallies,
  rename) and then the player's own until Draw again; Start builds it with `Event::build_planned`. The skill level is the game's three (`SSKILL`) under `rbr_season` names: Rookie 10 s, Professional 20 s,
  Champion 35 s and a stuck car is not helped (`--championship rookie|professional|champion`); the help text shows the
  penalty. The Team row (service crew) lists `rbr_season::team::team_offers` over the roster of `ai.ini`/`aidrv.ini`
  (`EventConfig::team`; `Event::crew()` sets the service park's repair times). The AI tables (`ai::load_ai`) are read
  once with the page; when they do not read the builder says so and Start stays off. The pool is every listed,
  startable map (`pool::items`; always every source, no Stages from row, user 2026-11-18: `StagePool::All`,
  the season crate keeps the others for saves), its length from the driveline (`.trk` kind 0x14, a BTB folder's `driveline.ini`),
  read on a thread and kept in `<files>/cache/drivelines/<map>.line` (path, size, mtime checked); an unreadable
  driveline drops the stage (RSF install 2026-11-05: 687 `.trk`, none encrypted, 209 MB). The event's stage profile
  (`pool::profile`) is `track::profile` over the kept points, `StageProfile::flat` without them. A stage launches like the Drive page's on the map's weather row of the
  itinerary's road (nearest row plus `--wetness` when none matches), `--clock`/`--start-time` from its clock, as a
  championship stage (`--championship` on the event's skill, `--championship-damage` the event's), with `--damage-in/-out`
  and `--result-out` in `<files>/championship/`. Screens: welcome, stage card (tyres and setup after a service or at the
  start, else kept; a Start order line "14th on the road · used road" from `Event::start_order`/`road_wear`: fresh, used or worn; a Rally line, the place and the gaps to the drivers either side), a stage's result (its top five and the
  player's row with gaps, the place on it and the places moved overall, the power stage's bonus; the last stage
  driven, or one picked by its name on the itinerary with "Latest" back), service (`common::park_card`, the itinerary's
  minutes; at the end of a leg after a retirement under Super Rally a restart card instead, no park: the car rebuilt, no `--damage-in`), rally over with points,
  the stage wins, the podium, the season's title fight ("3rd in the season · 12 pts behind ... · 60 pts still to win")
  and, when a rally follows, "Practice first (not recorded)": a yard trial (map 72) and a stage trial (the rally's first
  stage, its surface, road and clock), in the event's car and damage on the road's tyre, with no
  championship flags, no `--saves` and no files; its end changes nothing (`ChampionshipPage::trial`, `practice`), and
  event over (champion, the player's record: rally wins, podiums, stage wins, retirements). The standings show the
  places the last stage moved (⬆/⬇ from NotoEmoji: the default fonts have no ▲), the car on the name's hover, the last
  stage's column until the rally is over and Pts (and PS) after; a season adds per-rally points columns and a calendar
  (surface, length, the player's finish, the winner). `results.rs` reads them (stage times and winners, place changes,
  rivals, finishes, record). The builder's Rules row: Super Rally and Power stage. A bulletins card ("Since your last stage", `Event::bulletins`, the last 8 lines, "Show all" for the rest) sits
  above the standings. The page holds the real `Event` (no seam): `mod.rs` its turns, `words.rs` the settings' words and
  flags, `view.rs` the screen switch, `builder.rs` the setup screen, `running.rs` the championship's screens,
  `cards.rs` its cards, `table.rs` the standings' table, `results.rs` what they read from the results, and `common.rs` the shared cards, places, times and the service park. `--screenshot` draws them on an event the real `Event::build` makes from `championship_page::fixture`'s stages and AI stand-in
  (`championship*.png`, `championship-super-rally.png` a weekend's restart; `--screenshot-damage FILE` adds `championship-service-damaged.png`). The built-event test (`a_quick_rally_on_the_real_stages_and_ai_plays_through`, `RBR_DATA`) loads the real `ai.ini`,
  builds a Quick rally on the installed stages and plays every stage at a fixed pace, saved and read back before SS4 to end as the run never saved.
- School tab, after Championship (`pages::Page::TABS`, `school_page.rs`), no longer tagged experimental (user decision
  2026-11-07): the 17 rally-school lessons in their Basic/Advanced groups with each group's passed count (all open, user decision), each row its number in
  the group, title and grade pips; the detail its label (`RSM_LESSON_NRB/A`, the table's period dropped), title,
  instruction, cone guide with coloured markers (`brief_keys`), surface (from the lesson's setup file), the
  pass/perfect times from the map's `.dls` `Driveline` stream header (both 0: Untimed), the best result, the Drive
  page's car with a link there, what comes first (`Lesson::demonstrated`, the ride) and Drive lesson (Ride along
  for lesson 6; a double-click on a row starts it too). Results are the profile's school array (`Profile::school`,
  0 not passed, 1..3 Passed n/4, 4 Perfect), re-read on change. Drive
  lesson starts like the Drive page's Start on good weather (`command::start_school`, `rbr-standalone --school N`
  with `--saves`/`--profile`; `--tyre`/`--setup`/`--season-row` left out) in the Drive page's car, retail or RSF
  (user decision 2026-11-04: a car slot names no particular car outside a vanilla install). It is blocked while
  the viewer runs, without readiness, or without a Drive page car. In the viewer a
  lesson opens on its brief panel (the number, title, instruction and cone guide from `bstrings.eng`, the
  pass/perfect times when timed, Enter to start), driving shows a short Too slow/Too fast toast for the bank's
  incident codes (ours: no HUD consumer of them was found in 1.02), and the end its verdict panel (Perfect, Passed
  with the grade as pips, Failed; the time and the tier reached) in place of the stage result, over the results
  menu's Retry lesson and Quit (`hud::school`, from the live SCH1 record: the lesson, its state, the kept verdict,
  the times and the answer's last incident code). No countdown plaque shows in a lesson. The brief's confirm ends
  the start orbit, as the countdown's end does. A timed lesson's brief first plays its demonstration from
  `Ghosts\rse%d.arp` (viewer-only, `rbr_render::school_demo`: the player's car at the replay's pose, wheels at rest,
  from the chase camera, the HUD and the start lamps hidden under a "Demonstration · Enter or A: skip" hint, Enter
  or the pad's A skipping without confirming). Lesson 5's ride plays `rse5.arp` the same way from the in-car camera,
  and its end or skip sends the brief's confirm, ending the lesson with its award and the verdict panel.
- Times, after Replays in Library (`times_page.rs`, log in `times/`; user decisions, 2026-11-23): your best time per stage by car
  class or by car, per road (dry, damp, wet), under one physics id (`rbr_recording::physics`; a dropdown, default the physics a drive steps
  now), so NGP and ReRBR runs are never ranked together. Browser pattern: Best per class | Best per car, search, class, road, sort;
  inspector with the splits, "Your runs" (20), Watch and Drive again (the Rally page's car and stage). The Rally page's stage column
  says "Your best: time · class · road" for the stage and class under the current physics. Log: `times.tsv` (`gameplay.md` Saves).
- Replays, last in Library (`pages::Section::pages`, `replay_page.rs`): cached, newest-first headers from
  `<files>/replays`, searched by title or filename or conditions;
  malformed and unfinished files stay visible with their error. Rows show the stage time, how long ago it was recorded and
  saved road/cloud/precipitation/fog overrides; details include the stage start time and included penalties. A live
  window saves its last SPL1 beside the replay as `.rrp.splits`, distinguishing a finish, DNF and an interrupted drive;
  older replays without it show Time unavailable. Watch uses the saved presentation with the selected
  camera; Export offers 720p–2160p, 30/60 fps, an MP4 filename (default `<files>/videos/<title>.mp4`, numbered
  when taken; the replay's file name is on the title's hover), audio and progress from the viewer's log (ffmpeg on
  PATH). Replay exit never advances the championship. Files are kept until removed by the player.

### Texts and languages

What a player reads in the launcher, the HUD and the pause menu is in `crates/rbr-lang/lang/`, one file per language
(`docs/development.md`, Texts): English and Spanish (neutral, *tú*; a stage is a *tramo*, a setup a *reglaje*). `language`
in the settings is the player's pick in Settings > General; without it the texts are in the first of the system's
preferred languages there is a file for, else English (`language.rs`). The viewer gets the one in use as `--language`
when it is not English; a replay is watched in the watcher's. Still English in every language: 1.02's own
string table (the school's lessons, the service park's damage words), errors made in the format and converter crates,
the lines of a co-driver import (`content/kind/codriver.rs` parses them), season news and rally names already saved.
A language with long words needs its pages looked at (`rerbr --screenshot`, which reports overflows): the Rally page's
Setup row and the Cars page's filters have no room to spare.

### `launcher-settings.ini`

Form in `rbr-launcher/src/settings.rs`, folder in `rbr-launcher/src/home.rs`.

- Rally and Circuit offer **Car spec** on tarmac maps, including mixed BTB stages. Selecting Gravel saves the
  map number in `gravel_setup_maps`. The setup editor, automatic tyre choice and `--surface` follow the car spec.
  Manual tyres, road materials, weather, school and championship keep their own choices. The circuit editor
  follows the circuit even after the launcher restores the Rally map.
- Quality keys (`graphics_page::Graphics`): `grass`, `windscreen`, `road_relief` (`--enhance relief`, on but in Low),
  `motion_blur` (`--enhance blur`, user decision 2026-11-11: an option, off by default), `wet_roads`, `detail` (`low`, `high` or `ultra`: "Lighting detail", Low, Normal or Sharper shadows; 2026-12-03), `cockpit_lighting` (`low` or `high`: "Cockpit lighting", `viewer --cockpit-lighting`; 2026-12-17), `mirrors` (`on`/`off`), `reflection_updates` (`1`, `2`, `3`, `off`: "Reflection updates", every frame, 2nd, 3rd, or no live reflections: the car reflects the probes baked at load and the mirrors are off; `viewer --reflection-rate`) and `reflection_resolution` (`50`, `75`, `100`: "Reflection resolution"; `--reflection-res`); with none of them set, the preset is the graphics adapter's (`Quality::for_device`, 2026-12-16: discrete High, integrated Medium, else Low), applied once the window has its adapter. Presets: Low our lighting at detail low (user decision 2026-12-03: was the game's look), no grass, wet roads, windscreen or mirrors, reflection updates off, 50 %; Medium every 3rd, 50 %; cockpit lighting low on both (user decision 2026-12-17); High every 2nd, 75 %; Ultra every frame, 100 % (user decision 2026-11-25; `Quality::graphics`). A file from before: `mirrors = 1|2|3` reads as on at that rate when there is no `reflection_updates`, `off` as off (`settings` tests). The preset box is not stored: it shows the preset the
  keys match, else Custom; presets leave `motion_blur` and the render scale alone (`Quality::over`). The soft car shadow and our tyre marks are always drawn (user decision 2026-11-19; the `contact` and `marks` names left `ALWAYS_ON` and the viewer 2026-12-03, `--enhance` still accepting and ignoring them); their saved keys are not read. Our lighting is the only look (user decision 2026-12-03: the retail look removed); the saved `lighting` and `cabin` keys are not read, and `--enhance` accepts and ignores `lighting`, `cabin`, `anisotropy`, `decals` and `water` (always on). A Low preset with nothing to add passes no `--enhance`. A saved `surfaces` (the removed scanned surfaces) is not read. `grass` is `off`, `light`
  or `dense` (`graphics_page::Grass`; the earlier `on`/`off` switch's `on` is not read, so it takes the default).
- `perf_log` defaults off; on, the viewer logs with `viewer --perf-log <files folder>/logs` (`home::LOGS`, shown in General's Advanced).
- Every viewer start takes `--cache <files folder>/cache` (`home::CACHE`): the foliage shape test's marks kept between
  loads (`notes/renderer.md`, vegetation).
- `present` (`viewer --present`) defaults to mailbox, vsync on macOS: Metal has vsync or immediate only, so the launcher
  offers those two there (`Present::OFFERED`) and shows a saved mailbox as vsync (2026-11-02). `max_fps` (`viewer
  --max-fps`, one of `FRAME_CAPS`, 0 none) is the Frame cap: uncapped held at the display's rate.
- `hdr` (`viewer --hdr`, Display > HDR) defaults off: the highlights past an HDR display's SDR white (macOS
  EDR; Windows and Linux HDR10 or scRGB since 2026-12-12; renderer note, `hdr` row). Offered on macOS; on Windows and Linux only with
  `RERBR_HDR=1` (experimental, `hdr_output::offered`, 2026-12-12: without it the row is hidden and the viewer ignores
  `--hdr`), its hint naming what it needs there (Windows: Use HDR on; Linux: a Wayland desktop with HDR on). On Windows and Linux, with
  it on, `hdr_paper_white` and `hdr_peak` (cd/m2, `HDR_PAPER_WHITES`, `HDR_PEAKS`; 0 the display's: Windows' SDR
  content brightness and reported peak, else HDR10's 203 and 1000) pass `--hdr-paper-white`, `--hdr-peak`; macOS's EDR
  follows the display's brightness and shows neither. Asked for and unavailable, the viewer draws SDR and its loading
  screen says why (`hdr_output::choose`).
- Fullscreen resolution (2026-12-17, issue #20): `fullscreen_size` (`native`, the default, or `WxH`) passes
  `viewer --resolution WxH` on a single screen. Offered: Native, then 2160, 1440, 1080, 900 and 720 lines below the
  monitor's height at its aspect (`display_page::fullscreen_sizes`, labelled "1080p (1663 x 1080)"). The viewer
  fits it to the window's shape, at most the window (`rbr_render::stretch::fit`), draws the frame offscreen at that
  size (render scale a share of it), stretches it bilinear over the window and draws the HUD after at the window's
  size; triple and curved ignore it. Why: TAA and the post pass run at the frame's size, so render scale alone left
  5K at 28.5 ms against 1080p's 14.5 (scene 1920x1080 both, offscreen, M3 Pro); in the window, 3024x1890 TAA Low
  20.9 ms native, 8.2 ms at 1080p (1728x1080), about 5 ms at 720p. Unreal's secondary screen percentage is the same
  design. The stretched image's look is not yet checked by eye.
- Triple screens (`viewer --triple`, Display > Screen > Triple): `triple` (off), `triple_diagonal` (27 in, 10-65),
  `triple_bezel` (10 mm, 0-60), `triple_distance` (70 cm, 30-200), `triple_angle` (`auto` or 0-90, the side screens'
  turn), `triple_monitors` (left,centre,right names: with fullscreen, `--triple-monitors`, a window a monitor;
  unset or windowed: one window split in thirds). The FOV sliders set the centre screen's field of view; the true
  field of view readout takes a third of a spanned display's or the window's aspect.
- Screen section (Display, `screen_page.rs`, Setup Single / Triple, Shape Flat / Curved for Single; modelled on the
  FOV calculator, 2026-12-01): `curved` (off) and `triple` (off) as before, triple winning when both are on, so an
  old file's `curved = on` loads as Single + Curved; `screen_diagonal` (34 in, 24-65), `screen_radius` (1800 mm,
  800-4000), `screen_distance` (70 cm, 30-200); curved adds `viewer --curved D,R,DIST`. `screen_aspect` (unset: Auto,
  the default, from the monitor's pixels when fullscreen and known, else the window, 16:9 before known; the combo
  shows what Auto resolved to) or one of 16:9, 16:10, 21:9 (stored 43:18, the 3440x1440 panel's), 24:10, 32:9,
  32:10, 5:4, 4:3, applying to whichever setup is active; it replaces the pixel aspect in the field-of-view math when not Auto, and a curved panel or triple
  screens pass `viewer --screen-aspect W:H` (the flag itself lands from the other worker). `screen_units` (cm, or
  in; always stored in cm). Common screens fill size, aspect and curve (12 generic presets, Triple only the flat
  16:9 ones in its range; else Custom). Curve radius quick picks 1000/1500/1800/2300/3800R beside the slider. The
  readout is horizontal and vertical true field of view ("89° across, 25° high"), the viewer clamp, triple side angle
  and monitor-unknown notes kept; a top-down diagram (eye, screens to scale, field-of-view wedge; pure geometry with
  a unit test) updates live. `fov_from_screen` (off; Match my screen / Manual): on, `--fov` is the screen's true
  field of view (`Form::screen_fov`: flat whole width, curved whole panel, triple centre screen; to 0.1°, within
  30-120) and `fov` keeps the manual value; picking Curved or Triple turns it on. A `fov` the pause menu's Camera page
  wrote (it differs from the manual value at the reread) turns it off. Modelled on iRacing's monitor setup, Le Mans
  Ultimate's triple tool (slider locked) and ACC's view settings (2026-11-23).
- `[telemetry]` `udp = ADDR:PORT` (Settings page, Telemetry's UDP address; unset off): `rbr-standalone
  --telemetry-udp`, NGP's UDP packet ([ngp.md](ngp.md#udp-telemetry)). A value without a port after its last `:` is
  not read, sent or saved; the field warns while it holds one.
- `[telemetry]` `simhub = ADDR:PORT` (the same page; unset off, 127.0.0.1:6778 when switched on): `rbr-standalone
  --simhub`, SimHub's External Sim packet (`live/simhub.rs`: 734 bytes, layout 1.0, issue 18's definition), about
  100 a second of drive time, 10 while paused, none in a replay. Gear, rpm, shift points, gears, water, oil
  temperature (our car's; 0 for NGP's) and battery are the car's state's (CAR1), as the HUD's; the rest is NGP's packet's (`Packet`), for NGP's car and ours. The live
  telemetry tests compare each packet with the HUD's records of its frame. Not sent (0, or -1 for not available):
  steering wheel angle, oil pressure (the definition gives no unit), damage, slip, lock, lights, wipers, best time; a
  circuit's lap time is the race time. Not tried in SimHub yet. Its
  definition is `data/simhub/ReRBR.simdef`, rebuilt from the sender SimHub generated for issue 18 (the fields are
  that struct's members in order; `GameSignature` is the CRC32 of the lower-case unique id, which four published
  definitions and ours agree on; `TelemetrySignature` is the generated one). The launcher holds the definition and
  registers it on Windows (`simhub.rs`; at the switch and at each drive): the file in the player's folder, its path in
  `%LocalAppData%/SimHub/ExternalSims/Registrations/<unique id>.simlink` (SimHub's generated code and 8 of 10
  published projects; its manual also says `.shlink`). Elsewhere it is copied by hand (README, SimHub).
- Circuit page (`circuit_page.rs`, `notes/session.md`): the Drive page's twin for hotlapping, tab 2. It lists the BTB
  stages with `circuit = 1` (`Btb::circuit`, circuits only: the Drive page lists them as ones that cannot start, never
  takes one as its default, and its Start on one offers "Open Circuit") and the stages a scan on a thread finds to end
  where they start (`rbr_btb::circuit`), which stay stages on the Drive page too. Its Circuit field is the stage
  field's: the selection, starred, Browse… into a second `StageBrowser` over those maps ("Choose a circuit", its facts
  the best lap and the weather). It takes the Drive page's car
  (its own browser `Target::Circuit`), setup, weather, time of day, road and tyre (the page runs them with `Form::map`
  set to the circuit while it draws, then puts the Drive page's stage back) and adds the session's length (free
  practice or 1, 3, 5, 10, 20 laps; saved as `circuit`, `circuit_laps`). The best lap card reads `lap-records.ini` in the
  save folder every two seconds (the drive is another process): the best lap, its sectors' own times and the car. Start
  (`Form::page == Page::Circuit`) passes `--laps`, no ghost arguments, and prepares a candidate as a ring.
