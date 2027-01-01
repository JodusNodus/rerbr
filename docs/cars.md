# ReRBR cars

A car in ReRBR is one folder: a description of the car (`car.json`), one 3D model, and optionally an engine sound
and liveries. This page defines that folder. It holds for ReRBR's own cars, which come as packs ([packs.md](packs.md)),
and for cars a player adds. ReRBR's own are made in our repository rerbr-cars, whose `./car check` tests the points
marked **checked** and what else we ask of a car of ours.

## The folder

```
vw-golf-ii-gti-16v-gra/
├── car.json                              the car: name, class, physics, lamps
├── ngp.json                              its values on NGP's physics (optional)
├── {sources,MODEL}.md                    where car.json's numbers come from; where the model comes from, and its licence
├── Cars/
│   └── vw-golf-ii-gti-16v-gra/           the model, named as the car
│       ├── vw-golf-ii-gti-16v-gra.sgc                         meshes, nodes, collision bodies
│       ├── vw-golf-ii-gti-16v-gra.ini                         cameras, exhaust and engine points, materials per mesh
│       ├── vw-golf-ii-gti-16v-gra_shaders.ini                 materials and their textures
│       ├── vw-golf-ii-gti-16v-gra_settings.ini                the lamps' light points
│       ├── vw-golf-ii-gti-16v-gra_shader_settings_clear.ini   lighting values per material class
│       ├── vw-golf-ii-gti-16v-gra_gauges.ini                  dial needles (optional)
│       ├── gauges/                                            a working digital display (optional)
│       ├── textures/                                          DDS files
│       └── skins/<livery>/                                    liveries (optional)
└── Engine/                               the engine's sound, steady loops (optional)
    └── <ext|int>_<on|off>_<rpm>.ogg
```

- **One name (checked).** The car's id names the folder, the model's folder and the model's files. An id is lowercase
  letters, digits and hyphens: make, model, variant, class (`vw-golf-ii-gti-16v-gra`). The name shown to the player is
  `car.json`'s `name`.
- **Why `Cars/<id>/`.** The folder is laid out as a Richard Burns Rally install is, so one loader reads the original
  cars, RallySimFans' cars, imported cars and ours. The loader looks in the game install's `Cars/` before the car's
  own folder, so a model's name must not be one an install can hold. The id as the model's name rules that out.
- **One model (checked).** `Cars/` holds exactly one model folder. Texture paths in `_shaders.ini` are
  `cars\<id>\textures\<file>` and each file is there.
- **Paint and liveries (checked).** The model's own textures are its first paint. Each further livery is
  `skins/<livery>/textures/` with only the textures that differ, each replacing one of the model's by name. The
  launcher offers them by folder name beside the model's own. A car of ours wears its heritage paint, after its period works
  car, and has the maker's plain colour as the skin `stock`: a model with `skins/stock/` lists as "Heritage" and "Stock".

## Sound

`Engine/` holds seamless loops at steady rpm (**checked**): `ext` as heard outside or `int` in the car, `on` or `off` the
throttle, mono OGG Vorbis at 44.1 kHz, at least two rpm for each of the four. A loop holds a whole number of engine cycles
(two turns each) and starts at the same crank angle as the others, so they cross over in step. The game crossfades them over
the rpm and the throttle and sets the level itself. Our cars' are rendered by `scripts/engine-loops`, with no recording in
them.

The first of these that is there plays:

1. a sound the player imports for the car;
2. the bank `AudioFMOD.ini` names;
3. the car's own FMOD bank, `AudioFMOD/<name>.bank` with `<name>.strings.bank`;
4. `Engine/`;
5. ReRBR's default engine bank, picked by `car.json`'s `name`, `group`, `year` and turbo.

## car.json

The car description of `rbr-car-spec` (`notes/car-model.md`): `name`, `group`, `year`, the physics core (mass,
inertia, engine, driveline, suspension, tyres, brakes, aero, setups) and `lights`. **Checked:** it reads, and `name`,
`group`, `year`, the drive layout and the gearbox are set: `driveline.gearbox_kind`, and for an `h_pattern` box
`driveline.gear_engagement` (`synchro` or `dog`). Realistic shifting uses that gearbox; the player does not pick one.
A `synchro` box's gear whine is quiet; any other's is a straight-cut box's.

`engine.crank` says how the engine lies, which decides whether the throttle lifts the nose or leans the car: `across`
(gearbox on the left), `across_reversed` (gearbox on the right), `along` (gearbox behind the engine) or `along_reversed`
(gearbox ahead of it). Without it the engine lies across the car, or along it with rear wheel drive.

`tyre_set` is the tyres the car starts on in the launcher, `pro` (the default) or `classic`. State `classic` for a car whose
class ran on the rally tyres of the 1970s and 80s. The player can pick the other set.

A setup named `default-<surface>` is what the car drives with there. Any other setup in `setups` (the `Circuit` ones) is
listed on the launcher's setup lists by its name, read-only, on the surfaces of its variant, on the Physical profile. It
is a whole patch like a default, so it repeats the default's values. `driveline.gear_sets` names sets of forward gears;
with more than one the setup page offers them as Gear set (`driveline.gear_set_choice`, an index).

A suspension the physics cannot run as stated (a kind with no model, points missing or that do not close) is not an
error: the axle runs on another linkage, and the drive's log and the setup page's figures say so ("Not as the car's file
states"). A car of ours has no such line (**checked**).

A car of ours holds the core alone, no simulator namespace (**checked**).

For Physical, put `corners.<wheel>.tyre_start_pressure` in the setup patch for LF, RF, LR and RR.
Use **gauge Pa at the stage start**, including any warmers. For example, 180000 gives 180 kPa in
the garage and 1.80 bar on the HUD. A setup range for that field takes precedence over the existing
`tyre_pressure` range. Keep `tyre_pressure` for NGP. A stated tyre spring rate applies at the
catalogue reference pressure. See [older cars and saved setups](physical-reference.md#what-each-setup-key-does).

### Multilink suspension in Physical

Set the axle's `kind` to `multi_link` in `axle_geometry` and use the same kind for its two `suspension` entries.
Keep the usual wheel poses at init, motion ratios, spring and damper data. State the track and five links
of the **left** wheel at static ride height with the steering centred. Physical mirrors them for the right wheel.
Each `inner` is on the body and each `outer` on the upright. Order matters.

1. Give the two lower links first. The model holds the first outer joint at a fixed height when steering at fixed spring travel.
2. Give the two upper links.
3. Give the steering rod at the front or the toe link at the rear. Only the front rod's inner end moves with the rack.

Coordinates are metres forward, left and up from the ground under the rear axle centre.
`hardpoints_origin` places that origin in the car's frame. Set static camber and toe in degrees on `axles`.
Toe is per wheel, positive inward. Halve a symmetric axle's total toe before entering it.
The wheel centre at the stated ride height uses half the track and the specified tyre radius.
Translate hub-relative measurements to that centre. Put the spring-carrying lower link first.

This rear `axle_geometry[1]` example uses the [synthetic test car](../crates/rerbr-car-physics/tests/multilink.rs)
with a 0.31 m tyre radius. Use the actual car's dimensions for a pack.

```json
{
  "kind": "multi_link",
  "track": 1.6,
  "hardpoints_origin": [0, 0, -0.12],
  "wheel_links": [
    {"inner": [0.25, 0.35, 0.19], "outer": [0, 0.73, 0.17]},
    {"inner": [-0.10, 0.30, 0.19], "outer": [-0.045, 0.73, 0.183]},
    {"inner": [0.20, 0.42, 0.42], "outer": [-0.01, 0.70, 0.45]},
    {"inner": [-0.05, 0.42, 0.42], "outer": [-0.043, 0.715, 0.45]},
    {"inner": [-0.12, 0.35, 0.20], "outer": [-0.13, 0.72, 0.19]}
  ]
}
```

#### Checking a new axle

Run `cargo run -p rerbr-car-physics --example handling_probe -- path/to/car.json figures` from the game
checkout. Repeat with `SURFACE=gravel` for the gravel variant. The suspension uses the surface variant and
its default setup when present. Check both wheels for `MultiLink` and look for suspension warnings. A count of zero
extrapolated nodes means the linkage closed across the whole sampled range. Investigate nonzero counts
against the stops and rack limits, since the table extends slightly beyond them.

Compare the settled camber, toe, bump and droop with the source car. Check bump steer through travel
and both wheel angles at lock against measurements in the car's own tests. The
[published comparisons](../crates/rerbr-car-physics/tests/multilink/benchmarks.rs) show how a
reasonable static alignment can still miss the toe curve. Physical uses five rigid rods, one motion ratio
and a fixed height for the first outer joint during steering. Bush deflection and other spring arrangements
need separate evidence.

### Experimental suspension bushings

Omit `axle_geometry[a].bushings` for rigid mounts. Supply it only with evidence for the axle and
the loads of interest. Wheel alignment at design load already includes static deflection.
All four models use ISO car axes (x forward, y left, z up) and a positive `time_constant` in
seconds, the damping coefficient divided by stiffness. Choose one model per axle.

| `model` | Inputs |
| --- | --- |
| `wheel` | `modes` at the left hub, mirrored automatically for the right. Loads act independently. Suitable for a measured wheel response, including a strut car. |
| `axle` | `modes` at the axle midpoint and the axle's `track` in m. Both wheels move with the member. Use this model for a live axle. |
| `links` | Five `stiffness` triples in `wheel_links` order, each the inner bush rates along x, y, z in N/m. Zero fixes that direction. Requires working multilink geometry. |
| `wishbone` | Two `arms` pairs, lower then upper, each the positive axial and radial rates in N/m of each of the arm's two identical pivot bushes. Optional `ball_stiffness` in N/m at both ball joints and both tie rod ends and `bearing_compliance` in rad/(N·m) around x and z. Zero or omitted makes those parts rigid. Requires working double wishbones. |

Each mode gives the hub or axle movement per metre of deflection of one spring. Give `translation`
in m/m, `rotation` in rad/m and positive `stiffness` in N/m. A moment can then displace the hub
just as a force can turn it. The [GT86 trial](../harness/gt86_replay.py) (`--bushing-trial`) uses this
**guess** for a front axle. At the left hub, 1 kN to the left without a moment moves it 0.5 mm
left and turns it 0.10° right.

```json
{
  "model": "wheel",
  "time_constant": 0.02,
  "modes": [
    { "translation": [0, 1, 0], "rotation": [0, 0, -3.4906585], "stiffness": 2000000 }
  ]
}
```

Run the [handling probe](#checking-a-new-axle) with `figures` to see the response of each equipped
axle to 1 kN rearward and inward at the left patch. The opposite wheel stays unloaded on this rig.
Check the [static load cases](../crates/rerbr-car-physics/tests/bushings/race.rs) before
driving. Compare toe and camber as well as displacement. Record the load application point,
whether the brake is held, and whether the wheel is free to rise. The answers can change sign.

## ngp.json

The car's values on NGP's physics (**checked**: it reads), made with the car (`rbr_ngp_car::own`, `notes/ngp-fill.md`): all of them our
own, none another car's. They are not a whole NGP car. The launcher lays them over an NGP car the player has, into the installed
`car.json`'s `ngp` namespace, keeping the core. A car without the file drives on our own physics only.

## The model

Metres. x to the car's left, y up, z to the back. The rear axle is at z 0, the front axle at minus the wheelbase;
a wheel's node stands at its hub. The ground is at y -0.12 where `car.json` has it at z 0, the car at its tarmac ride: by
that the body stands at its height on every surface. Front faces are counter-clockwise about their normals.

| What | Names | Needed for |
| --- | --- | --- |
| Root node | `parent` | everything hangs from it |
| Wheels (**checked**) | `e_wheel_tarmac_lf`, `_rf`, `_lb`, `_rb`; `e_wheel_gravel_*` and `e_wheel_snow_*` for their own sets | drawn wheels and the wheels' places; without gravel or snow sets the tarmac set stands in |
| Outside | `e_body…`, `e_window_*`, `e_mirrorglass_*`, `e_wiper_*`, `e_light_*_lit` | chase and outside cameras |
| Cabin | `i_internal…` and the outside's other pieces as `i_…`, with `i_steeringwheel`, `i_needle_kmh`, `i_needle_rpm`, `i_window_f` | in-car cameras, the dials, the wipers' sweep |
| Crew | nodes `D_driver_use`, `D_codriver_use`; `D_hand R_gear`, `D_hand R_handbrake` (each with a ` p` node for the moved pose) | the seated crew and the driver's hands |
| Cameras (**checked**) | `[Cam_internal]` (`Pos`, `Target`, `Near`, `FOV`), `[Cam_bonnet]` in the model's `.ini` | the cockpit and bonnet views |
| Points | `[Point_exhaust1]`, `[Point_engine]` in the model's `.ini` | exhaust smoke and flames, engine damage smoke |
| Collision body (**checked**) | `c_e_body` | the car's contact with the world and its damage zones |
| Parts that come off (**checked**) | nodes `e_door_l`, `e_door_r`, `e_bonnet`, `e_exhaust`, `e_bumper_f`, `e_bumper_b`, `e_wing` and their bodies `c_e_…` | damage |

A model holds its body and its cabin once. The in-car cameras draw `e_body…` when there is no `i_body…`, the outside
cameras `i_internal…` when there is no `e_internal…`, and the ghost car is `e_body…` when there is no `ghost_…`.

The crew sit upright on their nodes, their hips 19 cm above; the driver slides up to 12 cm towards the wheel. In a low
car a seat node turned back about its x axis (more than 2 degrees) is a reclined seat: the figure leans back by that
angle about the hips, looking ahead, the legs rising by a third of it, and the driver stays where the node puts him.
Place the node so that his hands reach the wheel (0.56 m from the shoulder to the wrist) and the helmets clear the roof.

`<id>_gauges.ini` turns the dials' needles: a section per needle mesh, named by its node, with the `reading`, the values
`from` and `to` at the ends of its `sweep` (degrees, right handed about `axis`), its `pivot` and its `axis`. Model each
needle at its `from`. The readings:

| `reading` | Shows | On our cars |
| --- | --- | --- |
| `rpm` | engine speed, rpm | |
| `kmh` | speed, km/h | |
| `bar` | the turbo's boost, bar over the air | 0 without a turbo |
| `water` | coolant temperature, °C | 88 at the start, about 85 to 105 on a stage, 129 boiling, 150 the engine's end |
| `oil` | oil temperature, °C | 88 at the start, under about 125 on a stage, 180 the engine's end |
| `oilbar` | oil pressure, bar | about 1.9 idling at the start, 1.4 idling hot, 4.7 from about 3000 rpm, 0 stopped |
| `volts` | the electrical system, V | 13.8 running, 12.4 stopped, 10.5 on the starter |

There is no fuel reading: the cars carry no fuel. A car on NGP has no oil values and shows 95 °C and 4 bar.

`gauges/` makes a display's digits, bars and lamps work: one variant of an RBRHUD gauge (`rbr_formats::rbrhud` lists its
elements) with its `config1.ini`, sprite atlas and textures side by side. The config's `texture` is the display's
file in the model's `textures/`, which shows wherever the gauges are off.

Collision bodies are convex and closed, with at most 30 vertices and 56 faces each (**checked**; the physics' grid
holds no more), faces wound inwards. `c_e_body` carries the damage zone map. A part's body is centred on its own
node.

Materials are named in `_shaders.ini`; each mesh's face blocks in the `.ini` name a material and one of the
renderer's classes (`CarPaint`, `CarTextureNoDirt`, `CarTire`, `CarRim`, `CarLight`, `CarGlass`, `CarIntGlass`),
whose lighting values are in `_shader_settings_clear.ini`. A car needs no dirt map: the renderer lays dust, mud and snow
by the car's shape on the outside's (`e_…`) parts.

## Budgets

- **Textures (checked):** DDS with mips, sides a power of two, at most 4096. 2048 is the norm; 4096 is for a sheet
  the driver sits next to (the cabin, the instruments) and for the paint, which carries a livery's lettering.
- **Texture space:** share a sheet out by what is seen. Most of a cabin's surface faces away from the driver, so weigh each
  part by its distance and view: the steering wheel and the dashboard get the most pixels per mm. The wheels share one layout.
- **Folder size (checked):** 100 to 200 MB for a car of ours, liveries included, the meshes at most 36 MB. A livery is
  about 24 MB when only the paint is its own, with a small sheet for the trim it colours, and 45 MB with the whole trim.
- **Triangles:** no limit set.

## Licence and provenance

The model of a car of ours is our own work under the program's licence, GPL-3.0-or-later. Nothing in it comes from another
game's or a community car's model. Marks and names of others that a car shows (the maker's badge, the sponsors and
crew of a livery that reproduces a period one) are drawn by us and stay their owners'. The folder's `MODEL` file lists them,
says how the model was made and states the licence (**checked**: it has a `Licence:` line). Its `sources` file gives the source
of every number in `car.json`.

## Where cars live

| | Folder | Who writes it |
| --- | --- | --- |
| A car of ours, source | `cars/<id>/` in rerbr-cars; this repository holds no car | us |
| A car from a ReRBR pack ([packs.md](packs.md)) | `<player>/official/vehicles/<id>/` | the launcher, from the pack |
| A copy an earlier ReRBR left | `<player>/vehicles/<id>/` with a `builtin-version` file | nobody any more: it drives as it is, as version 0 of the pack of its id, and goes when that pack is installed |
| A player's car | `<player>/vehicles/<id>/` | the player; it stands before a pack's of the same id |

## The checks' car

The tests and scripts here that need a car (`scripts/gate.sh`, the physics' validation, the launcher's setup page) use one
published pack, the Golf. `data/checks-car.txt` pins it by id, version, address and SHA-256. `scripts/checks-car.sh` fetches
it once into `~/.cache/rerbr/checks-car/`, checks the hash and prints the folder; the scripts run it themselves. Rust tests
find the folder with `rbr_car_spec::fixture` (the feature `fixture`) and skip without it. A test that needs only some
`car.json` writes a small one itself.

`RERBR_CHECKS_CAR=FOLDER` names another car folder instead, for a build that is not published.

To raise the version, take the new pack's version, address and hash from rerbr-content's `catalogue.txt` into
`data/checks-car.txt`. When it drives differently, write the gate's new baseline (`scripts/gate.sh --rebaseline`). The NGP gate's
baseline, `data/playground-ngp.json`, holds the model's hash: record it anew (`scripts/ngp-playground-check.sh --record FILE`).

## Adding a car

In rerbr-cars, as `rerbr-cars/docs/process.md` says. Nothing changes here.
