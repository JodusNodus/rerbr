# Physical car setups (ours, design)

Design review from 2026-12-17, with later updates. See the [player setup guide](../docs/experimental-physics.md#setting-up-a-car)
and [setup resolution](physical-car.md#setups-phys-setups-spec-format-phys-spec-setup-files).
The launcher edits the car's core fields and saves JSON for Physical. NGP uses its own files.
D denotes a cited value, G a guess and S a setup choice.

## What a setup should do

A setup trades one thing for another per surface, stage and driver: grip against compliance (springs, bars, dampers on
rough ground), rotation against stability (bias, diffs, toe, bars), traction against top speed (gearing). For the
physical car:

1. Every key on the page moves the car the way a real car moves, by an amount of the right order.
2. No key is free: each gain has its real cost, so no setting is an exploit.
3. Spec cars (the Golf) get setups too, not only pack cars.
4. The player sees what a change does: figures beside the values before driving, a short report after.

## Per item

| Item | Real effect (source) | Physical car today | Missing |
| --- | --- | --- | --- |
| Springs, helpers | Ride frequency and platform; softer keeps the tyre loads steadier on rough ground, costs pitch, roll and travel; the axle's share of roll stiffness sets the balance. Golf II 16V coilovers 90/70 N/mm tarmac, 60/40 gravel (rallye-magazin forum, weak) | Read (`SpringStiffness`, helper rate and span, spring length); ride modes match the textbook (`physical-car-validation.md` R rows) | Physical adds [roughness below the mesh](physics-decisions.md#road-and-water) since 0.1.52. Its size on individual stages is uncertain |
| Dampers: bump, rebound, high-speed bump and its knee | Body control against tyre load swing; rebound holds the wheel down; high-speed bump for landings and holes; front against rear bump changes turn-in. ζ about 0.8 bump, 1.1 rebound (kth-2011-wrc-damper-model-ohlins-tpx); i20 R5 damper bulletin | Read, fast rebound too (the core has it, NGP's page has no key); our Golf and A110 state a knee at 0.1 m/s and a fast rate per setup | Damper heat and fade: none (low) |
| Anti-roll bars | Roll stiffness distribution: a stiffer front understeers more; softer or disconnected on gravel. Rally4 8-47 kN m/rad (evidence note) | Read; the Golf's twist beam is its rear bar (fixed). The front bar 17 -> 24 kN/m cut lift rotation 4.5 -> 3.0 deg/s (`car.json` sources) | None |
| Ride height (`StrutPlatformHeight`) | CG height: load transfer and roll-over margin; travel left before the stops; roll centre. Tarmac under gravel: 25-30 mm on an Escort (ford-rs-escort-rally-preparation-manual), 50 on the 205 T16, 45-88 on DS3 R3T, i20 R5, Fabia and Polo R5 (makers' setup sheets, `notes/data-hunt.md`) | The page's rows are the corners' spring free length (+ raises the car: Golf +10 mm gives CG +10.7 mm, Fiesta +10.2 mm; the core's `platform_height` alone lowers it, see `cameras-hud-launcher.md`); the CG is a body point, so it moves with the body. `platform_height` is a strut-geometry reference in our build (part of the strut's rest length, with the init pose re-derived by the import), not a ride setting: a core path edit of it alone sinks the car, so the page does not list it. | The stop gaps against the ride height; a real platform step (NGP's, with the pose re-derived) is not a core path edit |
| Bump and droop stops | End of travel; packers tune roll at the limit | Read (length, rate, damping). The page has the rate and the packers (`corners.<w>.bump_stop_packers`: the rubber touches sooner, the ride height stays; `bump_stop_length` is part of the rest length, so an edit of it would move the ride) | None |
| Camber | Keeps the loaded tyre flat under roll: a few % of peak cornering grip, optimum about -1 to -3 deg to the road; beyond it braking and traction lose; set by the tread's inner-outer temperature spread. Rally4 tarmac front -2.0, gravel -1.0 to -1.5 (autotecnica-2024-clio-rally4-tecnica, focusrs-forum-rally-alignment-specs) | Geometry honoured (a pack page's edits since 0.1.23); the brush gives camber thrust and MF 6.1's peak-friction term `1 - P γ²` on the inclination to the road (PDY3 2.4957, PDX3 0.94173, `rerbr-tyre-model` `camber.rs`; -0.7 % μ_y at 3°, -1.9 % at 5°). Measured (Golf, ramp steer at 80 km/h, front static camber, peak g): 1.2391 at +1.0, 1.2424 at 0, 1.2433 at -0.5, 1.2439 at -1.0, 1.2442 at -1.75 (the Golf's own), 1.2430 at -2.5, 1.2402 at -3.5, 1.2326 at -5.0 (before the term: rising from 1.2431 to 1.2477, monotone). The optimum is -1.5 to -2.0, where the outer front wheel is +0.2 to +0.5° to the road at the peak (2.6° of body roll gains 2.2°), the inner -3.5 to -3.7°; the curve is flat (0.03 % within ±0.75°, -0.9 % at -5°). Rear: 1.2477 at +1.0 falling to 1.2406 at -5.0 (was 1.2481 to 1.2399): no interior optimum, the axle's balance and thrust dominate. A straight stop: 31.4-31.5 m at every camber before; now 31.5 m at -0.5, 31.6 m at -1.75, 32.0 m at -5.0 front (1.307 to 1.294 g) | A rally tyre's own camber terms (one road set stands in); tread temperature across the width (three zones) |
| Toe | Front toe-out sharpens turn-in, toe-in steadies; rear toe-in steadies; costs drag, heat and wear. Escort manual: 1/8 in total toe-in on forest, 0-1/16 on tarmac | Read (`SteeringRodLength`; a pack page's edits reach it since 0.1.23); slip, drag, heat and tracked wear follow from the tyre | None |
| Caster, top mount | Self-centring and steering weight, camber gain with steer | `TopMountSlot` moves the geometry; caster and kingpin set the trail the force feedback reads | None |
| Brake bias, pressure | The rear locks first above the ideal front share `b/L + a h/L` (Golf: 0.624 + 0.2145 a); left-foot braking rotates the car | Read (`MaxBrakePressureFront/Rear`). Golf 0.75 locked the rear from 0.6 g; left-foot braking at 20-30 % pedal adds 15-35 % heading per metre (`physical-car-validation.md`); disc heat and pad fade modelled (`brakes.rs`) | Brake ducts or pad choice as setup keys (low) |
| Handbrake | Rear lock for hairpins; an AWD centre diff releases with it | Torque from the tarmac setup's percentage; centre release read | Per-surface value (`phys-surface-gears`, in progress) |
| Diffs: preload, power, coast, maps | Preload and lock give traction and stability against rotation; more lock on gravel; a plated front LSD pulls the car in on power (kloppenborg-2008-race-car-differential, chocholek-1988-torsen-differential, hancock-2006-active-differentials-thesis) | Read: preload, throttle, brake, speed maps | None |
| Gearing | Final drive and ratios: acceleration against top speed; shorter on gravel | `DropGearId` changes the final drive; the page's final drive is a choice among the pack's sets (a `values` list on the spec's setup param, filled from the `FinalDrive`/`DropGear` option rows; a spec with none has no row); the gear rows are not page keys. A spec's named gear sets (`driveline.gear_sets`, the Golf's three) are a choice, `driveline.gear_set_choice`, which `Car::resolve` fits | Gravel and snow drive tarmac's gears without a setup (`phys-surface-gears`, in progress) |
| Tyre pressure | +0.5 bar from 2.0-2.6 bar at 4 kN: cornering stiffness -11 to -14 %, longitudinal -14 to -17 %, relaxation length -21 to -26 %, peak grip +1.5-2.5 % (MF 6.1); hot pressure rises with tread temperature; lower on gravel (`tyre-evidence.md`) | Read: the 4 `Tyre<w> Pressure` keys (Pa) are `corners.<w>.tyre_pressure`, the running pressure, passed to the catalogue tyre (`Type::build_at`: vertical, cornering and longitudinal stiffness, carcass, patch; peak mu held; no gas law). A player's step on a car whose core states none sets the field to the edited absolute value (`player::restate`). NGP's tyre (and the experimental brush) use NGP's pressure factor | Hot rise with tread temperature; the longitudinal carcass; peak-mu trend (sets disagree) |
| Steering lock | More lock for hairpins | `MaxSteeringLock` is not a patching bind: no effect | Add `SteerLock` to `Bind::patches` (small) |
| Tyre type | Compound and pattern per surface and weather | The race's tyre picks the catalogue type | None |
| Engine map, anti-lag | Throttle map and anti-lag for turbo response | The `realistic` engine's ECU has anti-lag; no page key | A switch (low) |
| `LeftFootBrakeThreshold` | NGP's control unit input, read as the active centre diff's release under braking | No core field | Until active AWD control exists (low) |

## Gaps, ranked

1. Spec cars have setups: done (`phys-spec-setup-files`). The Physical page lists the car's values by core path with
   the spec's own `setup` ranges, else its namespace's import's (`notes/physical-car.md`, "Setups"); a spec car with no
   ranges lists none. The ranges are the namespace's (the reference pack's), not class rules; where the core states a
   value differently from its import (the Golf's brakes by total torque and front share, camber and toe by the axle's
   degrees) the row is the core's own field, with a guessed range (G). The Golf's own defaults
   (`default-tarmac`/`-gravel`/`-snow`, reviewed 2026-12-18 on whole stages and the pads, `physical-car-validation.md`
   "Golf surface setups": tarmac as it was, gravel and snow ride +20 mm for the 345 crest, snow's front share 0.78 is
   the pad's optimum, not lower; running pressures front 220 / rear 200 kPa, 230 / 210 on snow).
2. Tyre pressure: done (2026-12-18, `phys-pressure-wire`). The core field is `corners.<w>.tyre_pressure` (Pa, optional,
   absent = the type's reference), `rbr-ngp-car` maps the four `Pressure` keys (per surface setup, with the garage's
   `TyreOptions<w>` range) and exports them back, the physical build passes it to `Type::build_at`, and
   `physical::build` now prepares the tyres from the player's setup spec. Decided (user): the page's value is the
   running pressure by default. A car with none runs the type's reference. The [pressure trial](gt86-replay.md#playable-pressure-trial)
   interprets the same value at an assumed gas temperature without changing the saved setup. Installed packs (RSF, 102 zips):
   97 state it (the five NGP7 Rally2 cars, the Fiesta among them, do not, so they do not move), tarmac 200-260 kPa
   (median 200), gravel 200-250 (median 220), snow 260-310 (median 280), garage range 150-350 kPa step 1 on every
   car, no left/right difference. The gravel and snow types' references were re-based: gravel 220 (the packs'
   median, inside the real 2.0-2.4 bar hot), snow 230 (a studded tyre's hot pressure; the packs' 280 is above it, so
   a pack car on snow runs its 280 as a setting), `data/tyres/SOURCES.md`. Effect (handling probe, 80 km/h step steer
   peak lateral g at 0.06 / 0.12 / 0.25 of lock; stops unchanged, peak mu held): Golf front pressure -0.3 bar from
   220 kPa +5.6 / +5.2 / +1.0 %, +0.3 bar -4.8 / -4.5 / -1.4 %, stop 31.6 m throughout; pack cars at their own
   pressures against none: Abarth Grande Punto S2000 (200/200 front/rear) +0.7 / +1.6 / +0.9 %, Citroen DS3 R3-MAX
   (240/220) -3.8 / -3.4 / -1.5 %, Renault Clio Rally5 (220/200) -2.6 / -2.7 / -0.9 %, Porsche 911 SC RS Gr.B
   (200/260) +16.9 / +13.9 / +0.5 %, stops within 0.1 m. The [pressure trial](gt86-replay.md#temperature-and-pressure) uses carcass temperature only in replay.
3. Camber is modelled to first order: the peak-friction term makes -1.5 to -2.0° front the best on the Golf. The rear has
   no interior optimum, and camber does not yet move the tread's temperature across the width: three-zone tread
   temperature so camber can be set the way teams set it. One tyre set (MF 6.1 example, G), no rally tyre's data.
4. Per-surface gears and handbrake for pack cars: in progress (`phys-surface-gears`).
5. `MaxSteeringLock` not mapped: a small mapping change.
6. Figures beside the values: ride frequencies front and rear, roll stiffness share front, the ideal bias at 0.6,
   0.8 and 1.0 g against the set bias, CG height and static stability factor, speed at the limiter per gear. All
   computable from the resolved spec. Optional: a pad test from the page (`rerbr-car-tests`' manoeuvres headless:
   understeer gradient, lift and brake-in-turn yaw, a straight stop), shown against the default setup.
   Figures (done, computation only): `rerbr_car_physics::figures::figures(&mut Car) -> Figures` settles the built car on
   the flat plane and reads the model's own values (`Car::corner`, kinematics, the built bars and beam, brakes, gears):
   per wheel load and the front weight share; per axle track, wheel rate (the element's slope at rest over `J^2`, with
   flags for the helper and the bump rubber), sprung mass, tyre rate, ride rate and frequency, roll stiffness of springs,
   bar (the twist beam is in the bar) and total, with the front's share; CG height, wheelbase, static stability factor;
   the set brake share against the ideal `w_f + a h / L` at 0.6, 0.8 and 1.0 g; road speed at the limiter per gear
   (unloaded radius, driven wheels). `handling_probe SPEC.json figures` prints them (`SURFACE=gravel`); the Golf on
   tarmac: front 2.20 Hz, rear 2.42 Hz, roll share front 0.64, SSF 1.36, set share 0.78 against ideal 0.795 at 0.8 g.
   The choices are in the module's doc comment.
7. After a stage: tread temperature and wear per wheel, suspension travel used and stop hits, wheelspin and lock
   time. The step has the data.
8. Low: brake ducts or pads as keys (disc heat and fade are modelled), damper fade, an anti-lag switch, the left-foot
   brake threshold (active AWD).
9. Open: road roughness under the tyre below the stage mesh, which decides how much soft springs gain on rough
   ground.
