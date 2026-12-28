# Our cars on NGP

A car of ours states what it physically is (`car.json`, our core); NGP's physics reads an NGP pack. `crates/rbr-ngp-car` makes
one from the other. The evidence below was
measured on cars read from an Assetto Corsa install by `rbr-ac-cars`, the converter ReRBR had until 2026-12-24 (removed
by the user's decision, `status.md`; crate and its full note at `02b0c491a`, `notes/ac-cars.md`). "AC" below is those
cars' data. Cars added with it before then are ordinary spec cars in `vehicles/` and keep running.

## The car's own values (`rbr_ngp_car::own`, `ngp.json`)

Decided 2026-12-25 (user): what a car is on NGP is settled where the car is made, and ReRBR interprets nothing.

- rerbr-cars' `./car build` writes `ngp.json` beside `car.json` (`ngp-car own`): every value the fill below writes, by pack file, block
  and key, `*` for the three surfaces' shared ones. About 40 KB.
- Brake pressures use each surface's resolved disc sizes. When these differ from the common file, the surface's
  `CAR_ROOT/Drive` overrides the effective radius, disc mass, plate area and vent area as needed. The launcher
  creates this block even on packs that originally inherited every brake key. Regenerate `ngp.json` to take up
  changes in the conversion.
- The launcher lays it over the NGP pack nearest the car among those the player has (`ngp_fill.rs`, `Own::lay_over`; once, into the
  installed `car.json`'s `ngp` namespace). A car without an `ngp.json` gets no namespace. The pack gives what is left: lights, body parts,
  thermal and damage constants, texts.
- No other car's data goes out. `Own::of` fills the car from the two packs of its drive layout that are furthest apart and refuses when a
  written value differs. Laid over three unlike packs each, four of our cars gave the same counts on both pads.
- What the core does not state and NGP asks for is ours (`figures.rs`, a line of evidence each): pads, shift times, cooling, options'
  ranges, diffs. A pack's tyre is only its sizes and `Performance_NGP`, NGP's own model is the rest.
- The one tuned thing is the grip, `Performance_NGP` per surface and axle (`[ngp]` in the car's `car.toml`), so that the car on NGP
  drives nearest the physical car. Its square scales the tyre's stiffness as well.
- The options' `Tq` table is the torque at the wheels, after `DriveTrainLoss_NGP`; `MaxTorque_NGP` is the crank's (the table's peak over
  `1 - loss` in all 106 packs). The fill read the ratio as a scale before and gave a car 8 to 14 % too much.
- The final drives to choose among (the setup page's drop gear) are the car's own: the one it drives on, the longest and the shortest of its
  list (`gears.rs`). A pack has gear slots up to 12, which leaves three to a car of up to six gears and two to seven (the Sierra). The
  longest is the `Circuit` setup's gearing on the Alpine and the Saxo and within 1 % of it overall on the Sierra; the Golf's is 8 % shorter
  than its `Circuit` (road gears, and NGP's page has no gear sets), the 037's 6 % longer. `Circuit` itself is Physical's alone.
- NGP holds setup values to the options' ranges, and some packs restate common values per surface: both follow the car's.

Against Physical, 2026-12-25 (rerbr-cars' `./car ngp`; the mean distance over the cornering and braking figures, in their tolerances, at
grip 1 and at the car's own):

| | Tarmac | Gravel | Snow |
| --- | --- | --- | --- |
| Alpine | 1.67, 1.38 | 3.06, 1.69 | 2.36, 2.35 |
| Saxo | 0.83, 0.79 | 2.36, 0.64 | 1.90 (grip 1) |
| Sierra | 0.93, 0.81 | 1.97, 0.99 | 1.72, 1.42 |
| 037 | 1.42, 1.21 | 3.01, 1.23 | 2.08, 1.89 |
| Golf | 1.09, 1.08 | 2.38, 0.78 | 1.35 (grip 1) |

- Tarmac tuned again 2026-12-27, since Physical's tarmac tyres grip more (0.1.44), before and after: Alpine 1.85, 1.62; Sierra 1.09, 0.74;
  037 1.57, 1.29; 205 1.69, 1.31. The Saxo (1.14) and the Golf (1.36) keep theirs: more grip brings the Saxo no nearer and makes the
  Golf's stop on NGP longer. Gravel and snow are where they were.
- Roll at 0.8 g is within 6 %, 0-100 km/h mostly within 3 %. On one autopilot plan (RSF 179, 178, 162 at three quarters of the grip) NGP
  takes 1 % less to 4 % more time over the same road, without a spin.
- Left over: NGP stops about 10 % shorter from 150 km/h; the Alpine understeers more (its gradient on tarmac 0.21 against 0.09): with more
  front grip a hard step spins it. On snow NGP's peak grip is 5 to 25 % over Physical's; less grip brings the other figures no nearer. Not
  judged by a driver yet.

## The fill (`rbr_ngp_car::fill_ngp`, `load_peers`)

What `Own::of` takes the values from, and `ngp-car fill` on its own. Peers are loaded from the folders
given (`$RBR_RSF/rsfdata/cars`; never written to), and the fill takes the pack nearest the core: its drive layout and gear count (or the nearest
count: 4 gears take the 5-gear cars, 7 and 8 the 6-gear ones; the gear rows are laid out for the car afterwards), then nearest in log mass and log power. Our figures, the core's values and the encodings the slot table does not
own are written into that pack's text, it is imported through the slot table, and the source core is overlaid where
the import could not claim a value.

`SteeringRackRatio` keeps the reference's sign with its geometry (for a kept front axle a mismatched sign steers
the wrong way: `lk_nissan_180sx_96` steered the wrong way at 4.6 m/s on a median rack ratio, 41.2 m/s with the
nearest car's whole). The wheel geometry keys, with the setups' `TopMountSlot`, `SteeringRodLength`,
`StrutPlatformHeight`, `WheelAxisInclination`, `SpringLength`, come whole from the one reference car, because
positions mixed from different cars are not a suspension.

- Corpus facts: 42 NGP packs, about 1000 keys; of the keys a majority hold, 157/285 (`common`), 84/163 (surface file),
  77/201 (`r_`), 138/227 (`setups`) are identical in every pack.
- Sibling blocks repeat identifiers (four `Wheel` wrappers): peer files are held as block trees (`tree.rs` in
  `rbr-ngp-car`) and written back in order.
- Setup wheel keys belong with the wheel blocks: with the geometry from one car and the setup lengths from the median of
  others the R2 reached 34 m/s instead of 40 (bisect: `common`, `r_` swapped in were harmless; `tarmac.lsp` and `setups/`
  each cost it).
- `LightSystem` (18 of 42 packs, all `1`) is written if any peer has it. The original's anti-tamper check against
  `CarId` is not ported here (`notes/ngp.md`), so `CarId` is a hash of the AC folder's name.
- Brakes: wheel torque is `mu x pressure x piston area x effective radius` (`engine_driveline::brake`), `mu` the pad's
  `MidBrakeTempCOF_NGP`; the setup's `MaxBrakePressureFront/Rear` and `MaxHandbrakePressure` are solved from AC's
  `MAX_TORQUE x FRONT_SHARE / 2` per front wheel (rear: the rest), `HANDBRAKE_TORQUE / 2`, with the baseline's areas and
  radii. Brake-from-100 km/h, R2: NGP's own 0.99 g (tyre limited), the AC mod's torque 0.63 g (its own figure gives 0.71 g).
- Centre diff: NGP's viscous or locked centre diff with lock 0 is open, and the slipping axle takes the torque (Focus 2001: front wheels
  at 40 m/s surface speed at 0.7 m/s, 0-100 18.7 s; with a lock of 0.9 10.5 s). The core's lock, or its viscous torque, goes in
  `CenterDiff{Throttle,Brake}_00`; the 11-knot maps are a mapped diff's alone.
- Top mounts: `vecTopMount00..07` and `nTopMountPositions` (`r_*.lsp`) are geometry keys, taken whole from the nearest
  car like the joints (they were the median of the peers', mixed with one car's joints); a front kept from the
  baseline shifts them with the wheelbase like the joints. Gr.A E30 (both axles refused): the car drifted off the
  line with 0.5 steering held and left the road at 28.7 m/s; the baseline's own tarmac.lsp in its place gave 40.3
  m/s, now 43.4 m/s, 0-100 15.0 -> 13.4 s (NGP E30 12.6 s, 42.4 m/s).
- Differentials: for a torque-biasing diff, `<Axle>DiffThrottle_00` and `Brake_00` take twice the core's power and
  coast lock, capped at 0.99 (see [Differential locks](ngp.md#differential-locks)).
  An `AWD2` front diff is open (`0/0/0` in the spec): AC reads `[AWD2] FRONT_DIFF_*` and never uses them (the fronts
  are open on a massless carrier). `zl_nissan_skyline_r34` before/after: `FrontDiffThrottle/Brake_00` 0.5/0.03 -> 0/0,
  stage 504 (12000 steps): 0-100 11.00 -> 10.98 s, peak 46.1 m/s unchanged.

## Suspension geometry (`rbr_ngp_car::geometry`, `linkage`)

`axle_geometry` gives an axle's NGP strut keys from the core, with no donor; `pose` evaluates the keys (NGP's refresh in
f64, `wheel/refresh.rs`), `linkage::solve` is the car's own linkage as rigid bodies (the reference).

- NGP's wheel is a MacPherson linkage: the lower wishbone swings about `vecJointMount`/`vecJointAxis` (any line) with
  `WishboneLength`; the strut axis is fixed in the knuckle, the top mount (`vecTopMount` of the options' slot, not a wheel
  key) on the body; the steering rod closes about the strut. They are only numbers to NGP, so the points may fall
  anywhere, below the road too.
- What the strut must do: NGP loads it with the tyre's force along the slide axis, not through the wheel's path
  (`physics.md` "Force path"), so the slide axis' lean sets jacking and roll and has to be the contact patch's own path.
  `strut_for` puts the top mount at the ground on the steering line (unsteered: under the patch), the axis along that
  point's path, the tip further down the line and the wishbone across the tip's path. `corner` then trims the two
  lengths and the rod's inner end for camber, toe, track and steering gain over +-80 mm, and over +-150 mm at a tenth of the
  weight (without it toe went 13 to 46 deg off deep in the bump stop, and short wishbones stopped reaching). The right
  wheel is the left's mirror.
- Every axle kind our cars have is fitted: struts, double wishbones, and a wheel on one arm (swing axle, semi-trailing and
  trailing arm, twist beam) from the arm's own hinge, a live axle's from the hinge its links give a wheel going up alone. A real strut is not copied: its slide axis is not its patch's path.
  Over +-40 mm camber is within 0.35 deg and toe within 0.35 (the Alpine's gravel front 0.7); the fill's notes give each
  axle's figures over +-80 mm.
- A live axle (the Volvo 242). NGP's wheels move each on their own, so they cannot have both the axle's upright wheels in
  bump and its lean in roll. The wheel going up alone is between the two: on the pads 1.12 g against our 1.14, lift 6.1
  deg/s against 5.7. The wheel as the car rolls, a swing axle's motion, tipped the car over on tarmac (hard step). The springs
  stand closer together than the wheels: the rear bar is less by what they lose in roll (`beam_as_bar`), here under 0.
- Rest. Each surface's axle stands where its springs carry the car (`stance`, the physical car's own equilibrium), so
  the gravel ride height reaches NGP, with the bump and droop stops where the core's wheel has its travel. Rolling at 80 km/h the CG is within 2 to 3 mm of Physical's (Alpine, Sierra, 037); at a
  standstill it reads up to 22 mm high (Alpine), the tyres' scrub holding the leaning struts up.
- Frames. AC point (x, y, z) relative to the wheel centre, x toward the car's centre, y up, z forward -> NGP `_VF`:
  `x = side (half_track - px)`, `y = axle_y - pz` (rear 0, front `-wheelbase`), `z = ground_z + tyre_radius + py`. Evidence:
  the R2's AC strut top (0.16, 0.405, -0.053) from the wheel centre is 0.16 inboard, 0.41 up, 5 cm behind; the NGP
  pack's (0.525, -2.450, 0.720) against its centre (0.79, -2.49, 0.20) is 0.27 inboard, 0.52 up, 4 cm behind; arms' pivots along z (0.325 / -0.04 in the R2) = NGP's `vecJointAxis (0,-1,0)`
  (all 42 packs). A strut axis that is not upward and an upper ball joint that is not above the lower are refused.
- The vehicle-frame origin is not the ground: solving the 42 packs' static pose (spring force x motion ratio = wheel
  load; `SpringLength`, helper spring in series below its span, mass and CoG from `common.lsp`) puts the ground at
  z -0.03 to -0.2 (front and rear within 1 cm in each pack; R2 -0.123 / -0.124), static travel 0.16-0.20, which is above
  the bump rubber (0.12): `Params::ground_z -0.12`, `static_travel 0.17`. The pack's CoG z and body parts share that frame.
- Strut frame (`_SF`): origin at the lower ball joint (the wishbone's tip), `z` along the strut axis (up), `x` across it
  toward the wheel, as in the packs (`StrutDimX` is the top mount's offset, negative inboard: the top mount is at
  `(dim_x, 0, dim_z + travel)` from the tip),
  `y = z x x`. `WheelAxisInclination` turns the axle in the x-z plane (axle `(cos a, 0, sin a)`; camber is `-asin(axle.z)`,
  toe-out `asin(axle.y)`); `StrutDimZ + StrutPlatformHeight` is the strut's z extent at travel 0 (`physics.md`), the travel
  is the strut's, and the wheel rises 1.0-1.1 m per m of it (the R2: dz/dt -1.03 to -1.15). The rest travel the code
  sets (0.67 droop stop + 0.33 bump stop) is only the first pose.
- Signs, all from the geometry: `WishboneSign = sign((tip - joint) . (axis x radial))` is -1 on the left and +1 on the
  right in all 42 packs and in every converted strut (`the_right_wheel_is_the_left_mirrored...`); `SteeringSign` is the
  rod's closing side (corpus: -1 left, +1 right for 34 of 42 rack-behind cars, flipped for the 8 with the rack ahead),
  taken here as the one that puts the knuckle's x where the points have it. **`SteeringRackRatio` (common.lsp) takes the
  opposite sign of `steering_gain`** (degrees of wheel angle per metre of rack, left +x): the 8 packs whose rack is ahead of
  the axle have a negative ratio and a positive gain (A110, E30, Escort, Fiat 131, GC8, N14, Cosworth, DS3 R1), the
  other 34 the reverse; the converted R2 front (rack 6 cm ahead of the wheel centre in AC's data) steered the wrong way
  on the circle with the donor's +0.038 and drove with -0.038.
- Pairs of the same car (front strut, 40 mm of bump / droop, camber change deg; AC | NGP pack): R2 -0.46 / +0.84 | -0.57 /
  +0.98; Celica ST185 -0.28 / +0.90 | -0.56 / +0.97; Clio Rally3 -0.13 / +0.66 | -0.49 / +0.87; E30 -0.37 / +0.97 | -0.71 /
  +1.11; Escort Mk II -1.05 / +1.45 | -0.61 / +1.01 (same sign and size, the packs' curves are one template). Static
  camber and toe come from AC's `STATIC_CAMBER` (R2 -2.20, the pack -2.20 by its slot 3). Track change differs (AC -4 to
  -9 mm on bump, the packs +1), steering gain agrees in sign for every pair but the R2 (rack position differs between the
  two authors) and in size within 0.4-0.5 deg/mm.
- Chosen, not derived: `StrutPlatformHeight 0.025`, one top-mount position (`nTopMountPositions 0`, `TopMountSlot 0`, the
  options' `vecTopMount00`; `SteeringRodMin/Max` +-0.01 and `WheelAxisInclMin/Max` +-0.15 around the value are the caller's),
  `DriveAxleMountOffset -0.05`, the axes `vecSteeringAxis (1,0,0)`, `vecStrutHubAxis (1,0,0)`, deform axes and 0.05 maxima
  (identical in all 42 packs), `vecPosOffset_NGP` 0 (`vecDriveAxleJointPos_VF` is skipped by NGP's parser and nothing reads
  the drive axle's direction). `HubOffset_NGP` is a `Params` input: the hub point carries it.
- Wired into the fill: per axle `axle_geometry` with `Params { hub_offset: the pack's tyre `HubOffset_NGP` }`
  writes the wheel keys of the three surface files, the setups' four keys and `SpringLength` (`spring_free_length` at the
  load's part along the slide axis), the options' `vecTopMount00`, `nTopMountPositions 0`, rod and inclination
  ranges, and `vecPosOffset_NGP` 0. `SteeringRackRatio` is `-sign(gain) x 360 / (|STEER_RATIO| x |gain|)` (rack travel per
  steering-wheel turn: the lock's wheel angle over the gain; R2 -0.0587, the NGP R2's 0.038 has a smaller lock angle; AC
  Yaris's `STEER_RATIO` is negative: use the magnitude, with the sign the wrong way round the car steers into the verge).
- The physics holds a setup value to the options' range: a rod length or inclination outside `SteeringRodMin/Max` or
  `WheelAxisInclMin/Max` is clamped. A baseline made from median ranges and one car's setup values (the donor-free
  rear) drove with 0.3 of steering held on a straight until the ranges were written around the setup's values.
- An axle the generator refuses (a linkage that does not close, a wheel axle inclination beyond 0.6 rad) keeps the baseline's geometry; its inclination is solved for AC's static
  camber at the default travel, its spring length rebuilt for AC's load and rate there, and the ranges set around it; if
  the camber does not settle the axle's springs and camber stay the baseline's. A note names each.

## Derived groups (`rbr_car_spec::derive`)

Each constant and its evidence is in the doc comment. Where a car's source is silent:

- Frontal area: the projected silhouette of the best-LOD KN5's exterior meshes (body, glass, tyres; not the cabin, crew or helpers; `model::frontal_area`) on 1 cm cells, so the real area, no fill factor to guess.
  R2 2.12 m2 (77 % of its bounding box), Yaris 2.48 (78 %); installed NGP cars 1.85-2.29 (R2 2.17). NGP's `DragCoefficient` is `CdA / A`, so the drag force does not depend on `A` (drives with and without it: identical).
  Written to `FrontArea`. Protected models' positions are plain: their outline counts.
- Brake discs: outer radius `0.75 x rim radius` (typical fitments 0.72-0.77; the 42 packs' effective radius is 0.63 of the rim radius at the median, 0.54-0.79; this gives 0.61). Mass: the heat of a stop from
  200 km/h on that axle's share of the braking (the front share of `max_torque`), `share x M v^2 / (4 c dT)` with `dT` 200 K, `c` 450 J/(kg K), held between an 8 mm and a 32 mm ring of cast iron. R2: front 171 mm, 6.8 kg, rear 3.3 kg (NGP R2: 7.3 and 2.7).
  NGP keys: `BrakeMass` as is, `BrakeRadiusEff` = 0.81 of the outer radius (the middle of a 0.62 ring), `BrakePlateArea` = 0.857 of the ring's two faces (median of 84 installed discs), `BrakeVentArea` = 1.05 of it (61 of 73).
  The pedal pressures are solved after, with the new radius. The brake torque itself only enters through the front share.
- Engine: displacement from `ui_car.json` where it states one (a number with cc, cm3 or litre in `specs` or `description`: 30 of 432 cars), else `2 P / (bmep n)` from peak power at its rpm, bmep 12.6 bar naturally aspirated, 25.1 bar turbo (the
  engine calibration's 200 N m per litre). Against the 30 stated: median ratio 0.92 (turbo 19 cars 0.99, naturally aspirated 11 cars 0.89), 19 of 30 within a third (`examples/displacement_check`), so a guess to 30 % at best. Mass 70 kg per litre
  (a 1.0 L three-cylinder about 95 kg, a 2.0 L four 140, a 3.0 L six 190, from memory, not checked). NGP: `CylinderVolume_NGP` is a quarter of the displacement on every car (`rbr-engine`), `EngineMass_NGP` its thermal mass, 20.0 kg per litre in all 42 packs (19.5-20.5), so the spec's mass times 20/70.
  NGP's torque does not come from these keys (the WOT table): the R2's drive with and without the three groups is identical (12.73 s, 15.92 s, 39.2 m/s).
