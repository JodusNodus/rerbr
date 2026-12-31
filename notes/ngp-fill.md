# Our cars on NGP

A car of ours says what it physically is (`car.json`, its core); NGP's physics reads a pack. `crates/rbr-ngp-car` makes the one
from the other. Why each constant has its value stands beside it in `fill.rs`, `figures.rs`, `gears.rs` and `geometry.rs`.

## The car's own values (`ngp.json`)

What a car is on NGP is settled where the car is made: rerbr-cars' `./car build` writes `ngp.json` beside `car.json`
(`ngp-car own`), and the launcher lays it once over the NGP pack nearest the car among those the player has (`Own::lay_over`),
into the installed `car.json`'s `ngp` namespace. The core stays. A car without the file has no namespace and does not drive on
NGP.

- The file holds every value the fill writes, by pack file, block and key, with `*` for what the three surfaces share. The pack
  gives the rest: lights, body parts, thermal and damage constants, texts, and the tyre but for its sizes and grip.
- No other car's data goes out: `Own::of` fills the car from the two packs of its drive layout that are furthest apart and refuses
  when a written value differs. Four of our cars, each laid over three unlike packs, drove the same on both pads.
- One thing is tuned: the grip `Performance_NGP` per surface and axle (`[ngp]` in the car's `car.toml`), so that the car on NGP
  drives nearest Physical. Its square scales the tyre's stiffness too. rerbr-cars' `./car ngp` shows both side by side; look again
  when Physical's tyres change.
- A change of the conversion reaches a car when its `ngp.json` is made again.

## The fill (`fill_ngp`)

`Own::of` and `ngp-car fill` take the installed pack nearest the core (drive layout, gear count, then log mass and log power),
write our figures and the core's values into its text, import that through the slot table and overlay the core where the import
could not claim a value.

- **Tables.** `Tq` in the options is the torque at the wheels, after `DriveTrainLoss_NGP`, and `MaxTorque_NGP` the crank's: the
  table's peak over `1 - loss` in all 106 packs measured.
- **Ranges.** NGP clamps a setup value to its options' range (rod length, wheel inclination, springs, bars), and some packs
  restate common values per surface. Both are written around the car's own values, or the car steers by itself.
- **Diffs.** NGP's viscous or locked centre diff with lock 0 is open. The core's lock or viscous torque goes into
  `CenterDiff{Throttle,Brake}_00`; the 11-knot maps are a mapped diff's alone. Torque-biasing locks are doubled
  ([ngp.md](ngp.md#differential-locks)).
- **Brakes.** The pressures are solved per surface for the core's torque, with that surface's disc sizes. A surface whose discs
  differ from the common file's gets them in its own `Drive` block.
- **Drop gears.** A pack has gear slots up to 12. That leaves three final drives to a car of up to six gears and two to one of
  seven. The `Circuit` setup's gearing is Physical's alone.

## Suspension

NGP's wheel is a MacPherson strut at all four corners: a lower wishbone (`vecJointMount`, `vecJointAxis`, `WishboneLength`), a
strut whose axis is fixed in the knuckle with its top mount on the body, and a steering rod. To NGP the points are only numbers, so
they may fall anywhere, below the road too.

- NGP loads the strut along its slide axis ([Force path](physics.md#force-path)), so the axis's lean sets jacking and roll. The fit
  (`strut_for`) lays the axis along the contact patch's own path. A real strut's axis is not that path, so a strut axle is fitted
  like any other.
- `corner` then trims five lengths against the car's own linkage (`linkage::solve`) over 80 mm of travel, and over 150 mm at a
  tenth of the weight, or toe runs away deep in the bump stop. Over 40 mm camber and toe are within 0.35° of the linkage (the
  Alpine's gravel front 0.7°); the fill's report gives each axle.
- Fitted are struts, double wishbones, and wheels on one arm: swing axle, semi-trailing and trailing arm, twist beam, live axle.
- A **live axle**'s wheels cannot both stay upright in bump and lean in roll, because NGP moves each on its own. The fit takes the
  wheel going up alone, which is between the two: on the pads the Volvo 242 has 1.12 g against Physical's 1.14 and lifts at 6.1°/s
  against 5.7. The wheel's motion as the car rolls, a swing axle's, tipped the car over on tarmac.
- **Rest.** Each surface's axle stands where its springs carry the car (`stance`). At 80 km/h the centre of mass is within 2 to
  3 mm of Physical's (Alpine, Sierra, 037). At a standstill it reads up to 22 mm high (Alpine), because the tyres' scrub holds
  the leaning struts up.
- An axle the fit refuses (a linkage that does not close, a wheel inclination beyond 0.6 rad) keeps the reference pack's whole
  geometry: positions of different cars mixed are no suspension. Its inclination is solved for the core's static camber.

## Frames

- The core's: x forward from the rear axle, y left, z up from the ground. NGP's vehicle frame `_VF`: x lateral, left positive; y
  longitudinal, forward negative, the rear axle at 0; z up.
- `_VF`'s origin is not the ground. Solving the static pose of the 42 RSF packs (spring force times motion ratio against wheel load)
  puts the ground at z -0.03 to -0.2, front and rear within 1 cm of each other in every pack, and the static travel at 0.16 to
  0.20 m. The fill takes -0.12 and 0.17 (`Params`). A pack's centre of mass and body parts share its frame.
- The strut frame `_SF` has its origin at the wishbone's tip, z up along the slide axis, x across it toward the wheel. The top mount
  is at `(StrutDimX, 0, StrutDimZ + StrutPlatformHeight + travel)`. `WheelAxisInclination` turns the axle in the x-z plane.
- Signs, over the 42 packs: `WishboneSign` is -1 left and +1 right in all; `SteeringSign` is -1 left and +1 right in the 34 with
  the rack behind the axle and flipped in the 8 with it ahead. `SteeringRackRatio` has the opposite sign of `steering_gain`:
  with the wrong one the car steers the wrong way.

## Open points

- NGP stops our cars about 10 % shorter from 150 km/h than Physical.
- The Alpine understeers more on NGP (gradient on tarmac 0.21 against 0.09). More front grip makes a hard steering step spin it.
- On snow NGP's peak grip is 5 to 25 % over Physical's; less grip brings the other figures no nearer.
- No driver has judged our cars on NGP yet.
