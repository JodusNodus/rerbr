# NGP 7.4.778

NGP (Next Generation Physics, by WorkerBee) patches the 1.02 SSE executable in memory: retargeted calls, repointed
constants, code edits and per-car values in its own `.data`. ReRBR reproduces version 7.4.778 (`PhysicsRevision_NGP` 778).
None of its code runs here: its functions are ports in `crates/rbr-physics` ([physics.md](physics.md)), and the boot reads its
tables from the player's `NGP.dll` as data (`rbr_formats::ngp`, SHA-256 checked). The author cannot share source, so its
behaviour comes from the binary and from recordings. Each edit by address: `rbr-recomp/notes/ngp.md`,
`rbr-recomp/notes/ngp-replacements.md`, `rbr-recomp/notes/ngp-load-path.md` and `rbr-recomp/notes/ngp-ffb.md`.

- The DLL is `RBR_NGP_DLL`, else the install's `Plugins/NGP.dll`. The cars are NGP's `physics.rbz` (`--ngp-physics`), a
  community pack (`--rsf-car`) or a car file with an `ngp` namespace (`--car-spec`, [car-model.md](car-model.md)).
- NGP's `.data` words a step writes (air, drag factor, engine runtime) are typed (`ngp::layout::address`); its per-car words
  are set once by `ngp::layout::car_init`.

## Adding an NGP version

`rbr_formats::ngp::SUPPORTED` lists the DLLs the readers are verified for; any other is refused.

1. `ngp-compat CANDIDATE.dll [--reference 7.4.778's NGP.dll] [--rbz candidate physics.rbz]` finds what we read by its content
   in the candidate and compares tables and decoded code. "Reads unchanged" does not prove the physics is the same.
2. Record drives with that version (several cars, surfaces, damage) with the recording tools of tag `ngp-frozen`, and run
   them through the original comparison there ([verification.md](verification.md#original-recorded-drive)). All must be equal.
3. Add the hash and version to `SUPPORTED`, with the comparison's verdict and the drives as its evidence.

RSF's 7.5.779 compares as reads unchanged: all 25 ranges found, every table equal, `physics.rbz` the same but for the revision,
about 8 % of its code new or changed. It is known equal on one drive only (snow, Ford Focus RS WRC 06), so it is not in the
list.

## Stepping

- The step is 1/720 s. The load settles for 1500 steps (`rbr_gameplay::stage::NGP_LOAD_SUBSTEPS`), which its 40-step frames
  round up to 1520.
- The collision window is 20 steps. With `SUB_STEPPING` the contacts run on substeps 0, 4, 8 and 12 of 32; no recorded drive
  sets it.
- `stage::layout::init::stage_init` writes one of two material tables by the archive's revision: 778 and 779 take NGP's, any
  other the second, whose grip is the placeholder of the stock `physics.lsp` (static 0.3 on every material). A car on the wrong
  table has about a third of its grip.
- NGP reads the collision system through copies of its own; the boot builds them (`stage::layout::init::collision_copies`).
- The air follows the car's height from 293.15 K and 101,300 Pa (`car_body/atmosphere.rs`). The weather does not enter.

## Load path

- The packs' files go through the stock parser with NGP's key tables, read from the DLL (`rbr_formats::ngp`). NGP's edits to the
  constructors are in `engine_driveline/layout/engine_def.rs` (`NGP_WORDS`), `ntweak` and `load`; the test
  `ngp_definitions_match_the_game` compares the definitions with a dump of the game's.
- `ngp::layout::car_init` runs after setup adoption and says which car value each word comes from.
- Not ported: the check of a pack's values against its `CarId`. In the game a mismatch leaves three gears, and later ends the
  game.

## NGP .lsp keys

NGP adds 153 `*_NGP` keys and 15 materials (`Bendable_01..15_NGP`, ids 201 to 215) and renames 41 stock keys. The members and
the replaced keys are in [data/ngp-lsp-keys.md](../data/ngp-lsp-keys.md).

- Some new keys share a stock member: `DriveTrain_NGP` is `DriveType`, `EngineType_NGP` is `Turbo`, `Tq_xx_NGP` is `VExx`.
- `SubTics` and `vecDriveAxleJointPos_VF` are renamed in the tables, but NGP's own files still use the old names, so the
  parser skips them.
- `Features_NGP` packs the drivetrain type, the three diff types (from bit 12) and the damper features (from bit 16):
  `engine_driveline::diff::{drive_type, diff_types}`.

## Differential locks

- A torque-biasing diff (type 4) of lock `x` sets its lock torque each step to `(r lo - hi) / (r + 1)`,
  `r = (1 + x) / (1 - x)`, at least the preload (`engine_driveline::diff::biasing`). `lo` and `hi` are the outputs' torques with
  the last step's transfer in them, so with an axle torque `T` the lock averages `x T / 4`: half of what a limited-slip diff of
  lock `x` holds.
- Measured on a gravel ramp, rear axles with `x = 0.50` slipping at 1000 to 2000 N m on power: two lock torques over the
  axle's are 0.244 to 0.251 (Focus WRC 06, i20 WRC 2017, Mazda 323 BF).
- The car file states what a diff holds, so the import halves these locks and their ranges and the export doubles them
  (`rbr-ngp-car`, `Conv::Lock`). Viscous, mapped and locked diffs keep their numbers.
- NGP caps `x` at 0.99, so a diff that holds more than 0.495 saturates in NGP.

## Controls under NGP

- The filtered channels reach the car unquantized, and a gear is selected only when it differs from the drive's
  (`rbr_gameplay::control::ngp`, `ngp_direct_gears`). Replays keep 1.02's quantized payload.
- Ignition is a level, not a change. The starter cranks while it is held, 0.5 to 2.5 s, by the simulation's clock here and by
  the wall clock in the game.
- While the car's override timer runs (about 1360 steps after the settle) the input is a fixed control with the handbrake on.
- The clutch help (`vcu::clutch::launch_clutch`) takes two engine speeds per car. The Celica's 89.0 and 99.5 rad/s make it an
  anti-stall at idle; 1.02's 200 and 275 made it a launch clutch.

## Force feedback

Per step the steered wheels add their torque about the steering axis (`AddADC`); `car_body::steering_ffb` filters the sum (it
takes 0.5 of the new sum a step up to 7 m/s and 0.7 from 13 m/s, time constants of about 2 and 1 ms). Per frame NGP's curve
`1 - 0.975^(100 |T| / S)` (`rbr_world::ffb_curve`) makes the force, `rbr_gameplay::ffb` the device's magnitude, and
`rbr_input::ffb` sends it. 1.02's rumble never reaches DirectInput.

- **Units.** The sum is the rack's force in N; times `SteeringRackRatio` (the rack's travel per turn, m) it is 2π times the N m
  at the rim. The car `--car 2` checks: 9.56 /m times 0.0467 m over 2π is a 14:1 steering ratio.
- **What it is made of** (r40 circle on tarmac above 12 m/s): 0.77 lateral force through the caster trail, 0.30 the tyres'
  aligning moment, -0.075 the vertical load, 0.01 the longitudinal force. `--steer-breakdown` writes the parts of any drive.
- **Why each car needs its own sensitivity.** Over 24 RSF cars at 0.5 g on tarmac the filtered torque is 44 (Porsche 911 SC RS)
  to 184 (GR Yaris Rally2), while the packs' `ForceFeedbackSensitivity_NGP` spans 75 to 130. The steering load
  (`rbr_input::ffb::load`) shows how a car uses the wheel and suggests a percentage; nothing sets it by itself.
- **The gate** is open while driving (application state 1). NGP also holds it on a condition of the exe that is not traced
  (`0x5403e0` case 0xb). Between attempts NGP sends the last attempt's force for about 9 ms; ReRBR does not.
- **Bursts.** Under a smooth steering input NGP's force swings by 0.1 to 0.15 of full force at 10 to 20 Hz. RSF sends the same
  values, so they are NGP's own. The smoothing takes them down (8 to 30 Hz rms at 5 ms 0.90 of it, 10 ms 0.73, 20 ms 0.49); the
  force trails by about its value.

### Force from the tyres

`--ffb-tyres` replaces NGP's sum and filter by the front tyres' own torque, as Assetto Corsa EVO does. Its shared memory's force
(GT4, MX-5 ND2, A110 S) fits `a Mz + b Fy` of the front tyres with `b / a` 36 to 45 mm, linear and without lag. For the player:
[force-feedback.md](../docs/force-feedback.md).

- Each wheel's lateral force acts at the contact, one effective radius under the hub, about that wheel's steering axis
  (`rbr_standalone::ngp_ffb`), plus the aligning moment. NGP's own lateral part agrees in steady cornering, but on impacts and
  sideways slides it gives levers of metres.
- NGP's caster trail on the r40 circle, 102 cars: median 24 mm, 10th percentile 21, 90th 38, from 15 (Trabant, Wartburg) to 43
  (Punto S2000). Within a car it spans about two times. The pneumatic trail's median is 14 mm.
- Shape at 25 mm against AC EVO's (torque over its peak by front slip angle): the peak at 4 to 6° in both; at 1° 0.47 to 0.57
  against 0.31 to 0.40; at 10° 0.69 to 0.86 against 0.68 to 0.89. AC's 40 mm leaves too little lightening here, because these
  tyres' pneumatic trail is shorter.
- It goes light as the fronts lock (tarmac from 0.67 to 0.96 down to 0.26 to 0.47 within 0.2 s, gravel to 0.05 to 0.21), so a
  lock-up needs no cue of its own. It falls as the rear lets go, as NGP's does.

### Road texture

`--ffb-surface` adds the front wheels' longitudinal and vertical parts at 5 to 30 Hz (`rbr_ffb::surface_ffb`). Its change to the
force, median rms of 0.25 s windows: tarmac 0.016, snow 0.015, gravel 0.054, gravel and grass 0.070.

### Linearity

The force from the tyres is a straight line in the torque, NGP's force its own curve (`Options::linearity`,
`rbr_input::ffb::shape`). It follows the force model and is no setting.

### Soft lock

`rbr_input::soft_lock` scales the steering axis when the wheel turns further than the drive's rotation, and pushes back past full
lock. The drive's rotation is `MaxSteeringLock` times 720°, which equals RSF's `steering_wheel` for every NGP car in RSF's list.

### NGP 7.5.779's device calls

The exe creates one constant force (cartesian, two axes, gain 10000, infinite). NGP's thread sends `SetParameters` about every
1.15 ms with the direction {1, 0}, 78 % of the time with the value it had, and no smoothing. It sets neither autocentre nor gain.
Under Proton that ends as a constant force toward evdev direction 0x4000 with one `EVIOCSFF` and one play per report. ReRBR's
levels match RSF's in order over 10 s of a drive (5779 of 5815 samples), and both take 0.6 ms from the step's end to the wheel in
the median, 1.2 ms at the 99th percentile.

### Windows

DirectInput gives a force-feedback device to one exclusive open, and SDL's DirectInput joystick is one. So `rbr_input::ffb`
opens the haptic through the wheel's joystick first, and the launcher closes its joysticks while the viewer runs. With Logitech
Gaming Software a G29 lists two haptic devices before the wheel's own: one cannot reset, one has no axes. The device is chosen by
trying (`SHAPES`), and `ffb/dinput_probe.rs` logs what DirectInput answers when none takes a force.

### RSF settings

What an RSF drive takes, as seen in recorded drives (keys and precedence: `rbr_formats::rsf::settings`):

- The surface of the sensitivity is the stage's, not the setup's name.
- The head gasket durability is 10 in RSF with its toggle on, else 1 (`mem::runtime::head_gasket`).
- `adaptiveFFB`, `ffbBufferCycles` and `ffbMinFPS` do nothing in 778 or 779. No reader was found for `[Settings]`
  `ConstantForceMultiplier` and `ForceFeedback`.
- RSF sets the wheel's rotation outside the game, through the makers' tools.

## Shifting

Two modes (`Shifting` in `crates/rbr-input/src/shifter.rs`): simplified is NGP's direct gears and gear up and down in any car, with
the game's clutch help and gear guard; realistic is the car's own gearbox and no aids. A car whose file states its gearbox
(`driveline.gearbox_kind`) always has that one. RBRControls' `CarInfo.ini` is not looked up (owner's decision): neither its cars
nor the packs carry a gearbox type.

- The realistic H-shifter's two steps follow iRacing's model and real gearboxes. Its tolerances and rates are guesses, tuned
  by hand.
- Reverse in a synchro box waits for the free shaft: makers ask for the clutch held in 1 to 2 s (GM bulletin PI0735A) or 3 s
  (Mitsubishi's and Ford's manuals, seen second-hand).
- Oil drag goes on while the synchro works: it helps the cone slow the shaft and resists speeding it up
  ([Walker et al., after eq. 23](https://opus.lib.uts.edu.au/bitstream/10453/18339/1/2011000990%20%20fv.pdf#page=19)). Without
  it two recorded 2-3 shifts missed their clutch stroke; with it third went in within the first (0.43 and 0.36 s).
- NGP and the game's binding slots stop at sixth. Seventh gear (`Action::Gear7`) is ReRBR's and works on Physical only.

## UDP telemetry

`--telemetry-udp` sends NGP's 664-byte packet (`crates/rbr-standalone/src/live/telemetry.rs` has every field, its unit and its
source). SimHub's own packet is another one ([cameras-hud-launcher.md](cameras-hud-launcher.md)).

- NGP sends one packet per driving step, before the step; ReRBR one per live frame, after its last step. Neither sends in a
  replay, the countdown, the pause or past the finish.
- `harness/telemetry_udp.py exact` compared it with NGP 7.5.779's packets on four sessions (idling, driven, keyboard, joystick;
  up to 43,916 pairs): 146 to 161 of 166 fields equal bit for bit in every pair. The others are copies the game refreshes once a
  frame (`raceTime`, `speed`, `rpm`, `gear`, positions along the road), the step count (NGP counts one more) and five motion words
  within one unit in the last place.

## Decisions

| Choice | Reason | What would change it |
| --- | --- | --- |
| Only NGP's physics is stepped, never 1.02's | The owner's choice. NGP is what players drive | Nothing |
| The sensitivity is the player's; the steering load is only shown | The owner wants nothing learned from driving to change a setting by itself. A sensitivity from the car at rest would bring 18 cars within 0.76 to 1.15 of each other on tarmac, but it was not wanted either | The owner |
| Smoothing is off by default, one pole | The bursts are NGP's own. Two poles at the same lag did no better | A drive on a wheel |
| The force from the tyres uses each car's own caster trail | A fixed 25 mm is only the median car's | Nothing |
| NGP's torque unfiltered as a straight line: dropped | The filter is so light that it only swapped the curve for the line | Nothing |
| A braking and drive pull on the force from the tyres: dropped | Not felt on a wheel. It points with the cornering force 81 to 95 % of the time, so it only made braked corners heavier | A stage with one side on looser ground |
| A synthetic ISO 8608 road profile in the texture: dropped | The wheels ride the ground's bumps themselves, so it counted the road twice | Nothing |

## Open points

- NGP's handler can run the input on a thread of its own (byte `+0xd`): not traced, no recording has it.
- Live input under NGP without a recording: the direct gear action's value, the gear in use it compares with, the polling
  thread's timing, the profile's input grid.
- `ClutchHelp` 0: NGP skips the launch clutch when the scratch's launch mode is 0 (`0x537f5f`, `0x5380a4`). No recorded drive has
  it.
- Force feedback is checked against NGP 7.5.779 under Wine, not against 7.4.778 or on Windows. The tyres' force and the road
  texture are measured on traces only.
- How a per-car sensitivity of RSF reaches NGP is not seen in a drive.
- Telemetry not compared: `handbrake`, `clutch`, steering to the left, the race time of a playback.
- The rev lights have not run on a wheel on macOS or Windows, the realistic H-shifter not on a real shifter.
