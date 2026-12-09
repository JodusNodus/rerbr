# Assetto Corsa cars as NGP packs (experimental, proof of concept)

`crates/rbr-ac-cars`, CLI `rbr-ac-cars inspect|acd-check|convert CAR_DIR`. Reads a car of the player's own AC install in
place and writes an NGP physics pack (`common.lsp`, `<surface>.lsp`, `r_<surface>.lsp`, `setups/d_<surface>.lsp`) that
`--car-pack` runs. Physics only: the model is a donor's (`--car-model`). Tyre grip stays NGP's (user 2026-12-09: take
the tyres from NGP and the brush, import none).

## Reading the data

- `data.acd`: entries `{i32 name length, name, i32 size, size x u32 (low byte)}`, an optional `-1111` header. A plain byte
  is the stored byte less the key's byte at the same position (the key repeating per entry). The key is eight numbers
  from the car folder's name (`acd::key_from_name`, the algorithm of rustyAC's `acd.rs`, MIT OR Apache-2.0, ported from
  the game). Decrypted in memory only; nothing is written (user 2026-12-09: unpacked folders first, `.acd` in memory).
- Both copies present: the game reads the archive. Of 5 such cars compared, 4 differed in 1 to 2 files (`car.ini` of
  `ksk_nissan_skyline_r32_rm`, `ai.ini`, `proview_nodes.ini`): the folder can be stale, so `CarData::open` takes the
  archive by default. Test `archives_decrypt_to_the_folders_they_were_packed_from` (`AC_ROOT`).
- The user's install, 434 cars: 392 read. The 42 that do not: `AXLE`, `ML` (multilink), `COSMIC` suspension types (33),
  6 whose archive does not decrypt under the folder's name (packed under another name, or a DLC key), 2 Ferraris with no
  data at all, 1 without `STEER_LOCK`. Only `STRUT` and `DWB` are read.
- `power.lut` is torque (N·m) by rpm. A turbo's boost is `MAX_BOOST x (rpm / REFERENCE_RPM)^GAMMA` capped at
  `MAX_BOOST`, and torque `x (1 + boost)` (`AcCar::wot_torque`; AC's lag is not modelled).
- `INERTIA` is a box `[width, height, length]`, `I = m/12 (a^2 + b^2)`: pitch and yaw within 3 % of NGP's Fiesta R2
  for the AC mod of the same car, roll 34 % under.

## Conversion by donor (`convert`)

The donor is a pack of an NGP car with the car's drive layout (`Features_NGP` low nibble 4, 5, 6 or 7) and gear count
(`Gears` = gears + 2); anything else is refused. Set from the AC car: mass, inertia, centre of gravity y (wheelbase x
front weight, as the donor's 62 % of 2.53 m), wheelbase (front axle points move), `EffWheelRadius`, steering lock
(turns = degrees / 360), drag area, the 16-knot torque table and `MaxTorque_NGP` (the donor's ratio of table to
`MaxTorque_NGP` kept), idle, rev limit and the shift points scaled with it, engine inertia, gear and final-drive tooth
counts, hub masses, tyre dimensions, spring rates, slow bump and rebound damping, static camber. Kept from the donor:
thermal and wear data, brake pressures and discs, differentials, roll bars, hinge geometry, bump stops, downforce, tyre
grip, lights, body parts.

- Gears: ratio = `Gear / Pinion` (pinions 10 to 30). The final drive is slot 9 (`Gear / Pinion`, 1:1 in the R2, 3.44 in
  the Focus WRC) in series with the drop gear, slot 11, whose ratio is `Pinion / Gear` (R2 53/12): the drop gear is
  solved as final drive over slot 9. Written the wrong way round it gave 0 km/h (engine on the limiter).
- NGP's `Tq00..Tq95` in `r_*.lsp` are N·m at 0, 500 ... 9500 rpm.

## Without a donor (`convert CAR --out DIR`, `synth`, `corpus`, `tree`)

The baseline is made from the NGP cars installed (`--corpus DIR`, default `$RBR_RSF/rsfdata/cars`; 42 packs read here),
nothing stored: the peers are the installed cars with the AC car's drive layout and gear count nearest in log mass and
log power (up to 7). A key a majority of them hold is written with the median of their values (text and ragged tables
from the nearest); the wheel geometry keys, with the setups' `TopMountSlot`, `SteeringRodLength`,
`StrutPlatformHeight`, `WheelAxisInclination`, `SpringLength`, come whole from the nearest car, because positions mixed
from different cars are not a suspension. The AC values are then written over it as in the donor conversion. `--exclude
NAME` drops a car from the population (leave-one-out).

- Corpus facts: 42 NGP packs, about 1000 keys; of the keys a majority hold, 157/285 (`common`), 84/163 (surface file),
  77/201 (`r_`), 138/227 (`setups`) are identical in every pack.
- Sibling blocks repeat identifiers (four `Wheel` wrappers): the merge keys them by identifier and occurrence.
- Setup wheel keys belong with the wheel blocks: with the geometry from one car and the setup lengths from the median of
  others the R2 reached 34 m/s instead of 40 (bisect: `common`, `r_` swapped in were harmless; `tarmac.lsp` and `setups/`
  each cost it).
- `LightSystem` (18 of 42 packs, all `1`) is written if any peer has it. The original's anti-tamper check against
  `CarId` is not ported here (`notes/ngp.md`), so `CarId` is a hash of the AC folder's name.
- Brakes: wheel torque is `mu x pressure x piston area x effective radius` (`engine_driveline::brake`), `mu` the pad's
  `MidBrakeTempCOF_NGP`; the setup's `MaxBrakePressureFront/Rear` and `MaxHandbrakePressure` are solved from AC's
  `MAX_TORQUE x FRONT_SHARE / 2` per front wheel (rear: the rest), `HANDBRAKE_TORQUE / 2`, with the baseline's areas and
  radii. Brake-from-100 km/h, R2: NGP's own 0.99 g (tyre limited), the AC mod's torque 0.63 g (its own figure gives 0.71 g).
- Differentials: an axle's `<Axle>DiffThrottle_00` and `Brake_00` (setup `VehicleControlUnit`) take AC's power and coast
  lock; the centre diff's 11-knot maps keep their shape with AC's lock as the top. Not checked against handling.

## Runs (headless autopilot, `--rsf-stage 504 --flat-out`, release build of main, 2026-12-09)

| Car | 0-70 km/h | 0-100 km/h | Peak |
| --- | --- | --- | --- |
| NGP Fiesta R2 (donor) | 12.56 s | 15.70 s | 40.4 m/s |
| AC R2 Fiesta 2020 on that donor | 12.14 s | 15.36 s | 40.0 m/s |
| NGP Focus WRC 2006 (donor) | 9.51 s | 11.42 s | 45.4 m/s |
| AC GR Yaris Rally1 Gravel (`hdt_wdt_toyota_yaris_wrc`) on that donor | 11.08 s | 12.75 s | 45.4 m/s |
| AC R2, no donor, NGP R2 left out of the population, nearest car's geometry | 12.82 s | 17.78 s | 33.9 m/s |
| AC R2, no donor, NGP R2 left out, generated geometry | 12.26 s | 15.41 s | 35.2 m/s (path-limited) |
| AC GR Yaris Rally1 Gravel, no donor, generated geometry | 10.83 s | 12.49 s | 44.7 m/s |

(Times include the start wait; the path, not the car, limits the peak.) The R2 pair is the same real car, so it checks
the pipeline (with a donor, the geometry is the donor's) and, without one, the generated geometry: within 2.4 % of the
NGP R2 on both times. No oracle exists for the Yaris.

Smoke drive of the 24 rally cars that read (full corpus, the Fiesta R2 model as stand-in, 504 flat-out, 26000 steps): 22 reach
38-55 m/s, 0-100 km/h in 10.4-18.7 s with the start wait (Focus 2001, Polo WRC, DS3 WRC, Fiesta WRC are slow off the line,
not looked at); BMW E30 Gr.A peaks at 28.7 m/s. They are checks that a pack drives, not that it is right.

## Suspension geometry (`geometry.rs`, `linkage.rs`; `examples/geometry_check|survey|patch`)

`wheel_geometry(&AcCar)` / `axle_geometry` give every per-wheel key from AC's points, with no donor; `pose` evaluates the
keys (NGP's refresh in f64, `wheel/refresh.rs`), `linkage::solve` is AC's own linkage as rigid bodies (the reference).

- NGP's wheel is a MacPherson linkage: the lower wishbone swings about `vecJointMount`/`vecJointAxis` with `WishboneLength`;
  the strut axis is fixed in the knuckle, the top mount (`vecTopMount` of the options' slot, not a wheel key) on the body;
  the steering rod closes about the strut. AC's `STRUT` is the same linkage, so it converts exactly: 194 of the
  202 installed strut axles convert, all within 0.5 deg of AC's linkage over +-80 mm (166 within 0.05), the keys reproduce the
  wheel centre at rest to <1e-9 m (test `a_strut_is_reproduced...`, and `the_r2_front_strut_is_exact`, `AC_ROOT`).
- Frames. AC point (x, y, z) relative to the wheel centre, x toward the car's centre, y up, z forward -> NGP `_VF`:
  `x = side (half_track - px)`, `y = axle_y - pz` (rear 0, front `-wheelbase`), `z = ground_z + tyre_radius + py`. Evidence:
  the R2's AC strut top (0.16, 0.405, -0.053) from the wheel centre is 0.16 inboard, 0.41 up, 5 cm behind; the NGP
  pack's (0.525, -2.450, 0.720) against its centre (0.79, -2.49, 0.20) is 0.27 inboard, 0.52 up, 4 cm behind; arms' pivots along z (0.325 / -0.04 in the R2) = NGP's `vecJointAxis (0,-1,0)`
  (all 42 packs). Axles whose pivots are not along the car (the R2 rear, 21 of 784) are refused, as are 3 more (strut axis not upward, upper ball
  joint not above the lower).
- The vehicle-frame origin is not the ground: solving the 42 packs' static pose (spring force x motion ratio = wheel
  load; `SpringLength`, helper spring in series below its span, mass and CoG from `common.lsp`) puts the ground at
  z -0.03 to -0.2 (front and rear within 1 cm in each pack; R2 -0.123 / -0.124), static travel 0.16-0.20, which is above
  the bump rubber (0.12): `Params::ground_z -0.12`, `static_travel 0.17`. The pack's CoG z and body parts share that frame.
- Strut frame (`_SF`): origin at the lower ball joint (the wishbone's tip), `z` along the strut axis (up), `x` from the
  axis toward the top mount's offset (`StrutDimX` = that offset, the top mount at `(dim_x, 0, dim_z + travel)` from the tip),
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
- Approximated: a double wishbone (582 of 784 axles; NGP has no upper arm) becomes a strut whose axis, top mount (5
  parameters, Nelder-Mead from the arms' instant centre) fit AC's rigid-body linkage over +-80 mm for camber, toe, track, the
  strut travel against the wheel's and the steering gain, the rest pose weighted 25 times; rest camber then set exactly
  through `WheelAxisInclination`. Measured over the 392 readable cars: largest camber / toe difference over +-80 mm, median
  0.7 / 0.5 deg, p90 1.6 / 1.3 deg (AC's camber curves are often not monotone, a strut's is); `FitError` carries it.
  A strut whose ball joint is off the axis out of the lateral plane (axle not in the strut frame's plane) is fitted too.
- Chosen, not derived: `StrutPlatformHeight 0.025`, one top-mount position (`nTopMountPositions 0`, `TopMountSlot 0`, the
  options' `vecTopMount00`; `SteeringRodMin/Max` +-0.01 and `WheelAxisInclMin/Max` +-0.15 around the value are the caller's),
  `DriveAxleMountOffset -0.05`, the axes `vecSteeringAxis (1,0,0)`, `vecStrutHubAxis (1,0,0)`, deform axes and 0.05 maxima
  (identical in all 42 packs), `vecPosOffset_NGP` 0 (`vecDriveAxleJointPos_VF` is skipped by NGP's parser and nothing reads
  the drive axle's direction). `HubOffset_NGP` is a `Params` input: the hub point carries it.
- Wired into `convert` (`apply`): per axle `axle_geometry` with `Params { hub_offset: the pack's tyre `HubOffset_NGP` }`
  writes the wheel keys of the three surface files, the setups' four keys and `SpringLength` (`spring_free_length` at the
  AC load over the wheel's rise per travel), the options' `vecTopMount00`, `nTopMountPositions 0`, rod and inclination
  ranges, and `vecPosOffset_NGP` 0. `SteeringRackRatio` is `-sign(gain) x 360 / (|STEER_RATIO| x |gain|)` (rack travel per
  steering-wheel turn: the lock's wheel angle over the gain; R2 -0.0587, the NGP R2's 0.038 has a smaller lock angle; AC
  Yaris's `STEER_RATIO` is negative: use the magnitude, with the sign the wrong way round the car steers into the verge).
- The physics holds a setup value to the options' range: a rod length or inclination outside `SteeringRodMin/Max` or
  `WheelAxisInclMin/Max` is clamped. A baseline made from median ranges and one car's setup values (the donor-free
  rear) drove with 0.3 of steering held on a straight until the ranges were written around the setup's values.
- An axle the generator refuses (live axle, a linkage that does not close, left and right axle inclinations that differ
  by more than 0.05 rad or lie beyond 0.4 rad) keeps the baseline's geometry; its inclination is solved for AC's static
  camber at the default travel, its spring length rebuilt for AC's load and rate there, and the ranges set around it; if
  the camber does not settle the axle's springs and camber stay the baseline's. A note names each.
- Check runs of the pieces: R2 front keys and `SpringLength` on the converted R2 donor pack, rear the donor's, rack ratio
  -0.038: 504 flat-out peak 40.0 m/s, 0-70 11.97 s, 0-100 15.18 s (NGP R2 40.4 / 12.56 / 15.70, the converted pack on the
  donor's own geometry 40.0 / 12.14 / 15.36); the circle on map 85 held 0.76-0.96 g at 17-20 m/s against 0.83-0.85. Zeroing
  `vecPosOffset_NGP` leaves that 504 drive's trace byte-identical.

## Open

- Hinge geometry: built and wired ("Suspension geometry"). Open: rears whose pivots are not along the car (the R2's torsion
  beam, the E30), DWB camber curves a strut cannot follow, live axles, the slow launches above.
- Differentials (AC power/coast/preload against NGP's 11-point maps), brakes (torque against pressure and piston area),
  roll bars (different units), downforce (`CL`), turbo keys.
- Gear counts: a car needs peers with its drive layout and gear count (`nearest` names what exists).
- Visuals: built ("Car models"). Open there: lamps lit, damage, needles and displays, wipers, mud; sound (the added car uses its template's bank).

## Car models (`model.rs`, `rbr-ac-cars model CAR --template NGP.sgc --out DIR [--skin NAME] [--name NAME]`)

Writes `Cars/<name>/` (`.sgc`, `.ini`, `_shaders.ini`, textures) that `viewer --car-pack <pack> --car-model <.sgc>` draws.
Uses the model writer in `rbr-car-model` (`Piece`, `Face`, `Style`, `split`, `sgc_file`, `ini_file`, `shaders_file`, `Template`; no
DiRT dependency, `rbr-dirt-rally` uses it too) and `rbr_ac_tracks::assetto::kn5`. The template keeps its
hulls, helpers, cameras, crew and settings. Not done: lamps lit, damage, needles and displays, wipers, mud, wheel sharing.

- KN5: `<car>.kn5` is the best LOD, the largest `.kn5` that is not `collider`, `codriver` or `_lod_*` (Yaris: `toyota_yaris.kn5`
  93 MB beside `_lod_b/c/d`, 2.6/1.2/0.4 MB; R2: one 191 MB file). Every mesh has `lod_in = lod_out = 0` in both, so LODs are separate files.
- Frame = the data's: x left, y up, z forward, right handed (R2 `tire_lf` x +0.75, engine z +1 to +2, `STEER_HR` x +0.15 to
  +0.48 in a left-hand-drive car). To the model: `z` mirrored, normals' z negated, triangle order flipped where the mesh
  winds counter-clockwise about its normals (decided per mesh from the normals).
- Parts by mesh name: dropped are helpers, the glass copies (`Glass_INT`), the instruments' cards, needles and LEDs, the crew's
  models (`copiloto_*`), `LIGHT_*` cards, shadows, the undersides of panels (`hood_int`). The cabin is below. Wheels: the four `tire`/`tyre` meshes (corner from the centre's sign x and z), with every other mesh whose box
  centre lies within 0.75 radius of the tyre's centre (rim, disc, bolts; not `caliper`): node at the hub, vertices about it
  (R2: 3 meshes a wheel, Yaris `OZ_*`, `Tire_*`). Windows: blended meshes named `window`/`glass` that are not lamp lenses,
  by place into `e_window_{f,b,lf,lb,rf,rb}`. The rest, lamp lenses and calipers included, is `e_body` (split at 60000).
- Fit: the KN5's wheel centres' mean on the pack's (rear axle z 0, front `-wheelbase`, hub y `ground_z + tyre radius` with
  `Params::ground_z` -0.12, x +-track/2 from the data): the wheels sit on the physics' rest hubs, the body between them. Mesh
  against data wheelbase: R2 2.491 / 2.490 m, Yaris 2.568 / 2.630 m (the body is 3 cm short at each axle). Template hubs
  (Fiesta R2 2019) are 2.518 m apart at y 0.206: not used for the fit, only reported.
- Materials: key = diffuse texture, normal, shader class. `CarGlass` (opacity = the texture's alpha, 90/255 where it has none) for
  every blended or alpha-tested material, `CarTire` for `ksTyres`, `CarPaint` where the skin overrides the diffuse (alpha 110
  as specular), else `CarTextureNoDirt` (alpha 255). `txNormal` (not `flat*`) is written as is (DirectX green, the renderer's
  bump convention). Textures longer than 2048 are halved, BC7 with mips. The skin is `skins/<first by name>/` (or `--skin`):
  its files replace the KN5's textures of the same name.
- Cockpit (`interior`, `steering`, `seen_from_cockpit`): `Kind::Interior` = `INT_*`, `COCKPIT_*`, `seat*`, `shifter`, `handbrake`, `pedal_*`,
  `*_door_l_int*`, `*_int_hud` (not the glass, needle, LED, screen, crew or exterior-panel `_int` meshes), written as `i_internal` (every part)
  and `e_internal` (parts of 500 triangles and up: the outside copy seen through the windows), materials as the exterior's. `i_body` = the
  exterior meshes named hood, bonnet, mirror, wiper, fender, door, wing that lie ahead of the eye (the cockpit draws only `i_*`). The wheel
  (`STEER_*`; Yaris `INT_Steer_*` but not `shaft`, `spring`) is `i_steeringwheel` and `e_steeringwheel`: node at the box's centre, `z` = the
  thinnest direction of its vertices toward the rear (power iteration on the covariance), vertices and normals in that frame (R2 hub
  0.316 0.723 -1.484 against the template's 0.309 0.799 -1.485). Eye: `car.ini` `[GRAPHICS] DRIVEREYES` (`dash_cam.ini` `POS` is the same
  value) through the body's frame, `Cam_internal`'s `Pos` 0.5 m ahead (the renderer moves back 0.5; as `car_pack`'s `COCKPIT_BACK`): R2 eye 0.347 1.005
  -1.013, Yaris 0.320 1.001 -1.286. The cockpit view of both cars shows dash, cage, wheel, door, mirror with no gap (`/tmp/acc/*-cockpit.png`).
  Static: needles, the display, LEDs, pedals, shifter, wipers. The R2's cluster is dark. `driver_base_pos.knh` is the driver skeleton's pose
  (nodes `SCENE_ROOT`...), not read.
- Occlusion materials: the Yaris's interior and carbon use `int_ao.dds`/`ext_ao.dds` (the occlusion map, near white) as `txDiffuse` and
  `txMaps` with a grey `ksDiffuse` 0.05 to 0.35 (`ksPerPixelMultiMap*`); written as is the cabin came out light grey. The texels are scaled
  by `ksDiffuse` (a linear factor, so its 1/2.2 power on sRGB bytes), in half-stop levels (`tint`): 8 textures for 30 materials. The factor
  is a guess at AC's lighting (sun x `ksDiffuse`), judged by eye, not against AC. The R2's textures are real colours and untouched.
- Crew: the template's driver and co-driver stay (the writer mirrors them if the wheel's side differs; here both are left-hand drive). Seat
  boxes against the template's `D_driver_use`: R2 centre x 0.295 z -1.188 (node 0.352 -1.139), Yaris 0.316 -1.175 (node 0.295 -1.105): within
  7 cm. The viewer's driver sits in the seat with hands on the rim (side shots `/tmp/acc/*-side.png`); the renderer fits the hands to the wheel.
- Yaris rear: `Trunk_Glass_Black` (1300 triangles, opaque, `black_bracket.dds`, `ksDiffuse` 0) is a copy of the pane (`Trunk_Glass_EXT`) of the
  same area (0.47 m2): AC draws the rear window black. It is body here, so the rear glass looks dark; dropping `glass_black` meshes (they
  are 0.45 m2 of `Glass_Black` on the front glass area too) shows the cabin. Kept as AC has it.
- Wheels: the format has no shared geometry (each mesh record carries its own vertices), so the three classes are written three times:
  Yaris sgc 22.6 MB, 12 wheel meshes of 25000 triangles about two thirds of it; R2 10.3 MB.
- Checked 2026-12-09 (viewer chase and `--flyby` shots at Wythop, `/tmp/acm`): the R2 and the Yaris Rally1 draw with paint and
  decals right way round, glass, wheels in the arches, no inside-out faces, 0 missing textures and 0 bad triangles. Seen: the
  the Yaris's wheels carry 25000 triangles each (written three times, one per class). Then with the cockpit: front, rear, low, side and cockpit shots of both cars (R2, Yaris at Wythop, autopilot to frame 3500, `--view cockpit`).

## Adding to the launcher (`add.rs`, `rbr-ac-cars add CAR [--skin NAME] [--cars DIR]`, `list-addable [AC_ROOT]`)

One command makes an AC car a car of its own in the launcher's added cars (`<player folder>/cars`, as DiRT's `add-car`;
`--cars` picks another folder, `CAR` is a folder or a name under `$AC_ROOT/content/cars`). Written there:
- `rsfdata/cars/<ui name> (Assetto Corsa)/`: the donor-free pack (`convert_synth`, peers = RSF's packs and the added
  cars' own, those of ours left out). Name: `ui/ui_car.json`'s `name`, else the folder's. A car without peers for its
  drive layout and gear count fails before anything is written, with `nearest`'s message.
- `Cars/AC_<folder>/`: `model::convert` on the template. Template rule: of the added cars (`cars.ini`, ours `AC_*` and
  `DiRT_*` excluded) whose model has `<name>.sgc`, `.ini` and `_settings.ini` (exact case: a download with `5GTT_settings.ini`
  beside `5gtt.sgc` fails the writer on a case-sensitive file system), the one with the AC car's drive layout (`FWD`,
  `RWD`, `4WD`/`AWD`) and the nearest wheelbase (left and rear left wheel centres of the `.sgc`), then the first by name;
  any layout if none has it. The template supplies hulls, cameras, crew and the bank.
- the section `[<pack>]`: the template's (group, drive, year, revision, bank) with `name`, a new `id` (highest + 1; the
  same on a re-add), `model = AC_<folder>/AC_<folder>`, `model_name`. Group and revision are the template's, not the AC car's.
- Adding again replaces the pack, model folder and section (physics staged in `rsfdata/cars/.<pack>.new`, renamed in
  when the model succeeded). The launcher's removal drops the section and the pack folder; `Cars/AC_<folder>/` stays, as
  DiRT's `Cars/DiRT_<car>/` does (the launcher prunes models only when it adds a download).
- Launcher Import (`crates/rbr-launcher/src/content/kind/ac_car.rs`, one row in `KINDS` after the track kind): a folder or
  archive (zip, 7z, rar) holding a folder with a `.kn5` and `data.acd` or `data/car.ini` and not a track's
  `data/surfaces.ini` (`car_dirs`; each car of a pack is offered, the outermost folder wins). Unpacked into a hidden folder in
  `cars/`: only `data.acd`, `data/`, the model `kn5_path` picks, the first skin, `ui/ui_car.json`, `sfx/*.bank`; the folders
  are lower-cased as the converter reads them. Then `add::add_stoppable` on a thread with Cancel (checked between steps and
  textures: the staged pack and the model folder are removed). The peers are the listed packs' folders (`Known::packs`)
  and the added cars'. A car whose pack exists is refused as "already added" (the track rule; `add` itself replaces).
  Failures show in Last import as "can't be converted: <why>". Cars lists it as "Added by you · Assetto Corsa import"
  (pack folder suffix ` (Assetto Corsa)`); Get more cars links AC Rally Central's cars page (a link, no download). Removal
  drops the pack and the section; `Cars/AC_<folder>/` stays. Checked with `AC_ROOT=… RBR_RSF=… cargo test -p rbr-launcher
  a_real_car -- --nocapture` (R2 zipped, added in about 60 s, cancel clean, re-add refused).
- Sound: the car's `sfx/<folder>.bank` (any case) is copied to `AudioFMOD/AC_<folder>.bank` with its `GUIDs.txt` as
  `AC_<folder>.strings.bank` beside it, and the section's `bank = AC_<folder>` replaces the template's. Only when
  `Bank::playable` (an engine event with recordings, every recording in PCM or a Vorbis setup the player has); else the
  template's bank stays and a note says why. The launcher's removal drops both files with the section. How the player
  reads AC banks: `notes/sound.md` "Assetto Corsa banks". The R2 and the Yaris WRC play; 206 of the 252 AC cars with
  a bank do (`rbr-formats` test `every_ac_bank_reads`).
- Skins: the first (or `--skin`) only; the launcher's Skin box lists the model's own `skins/`, which `model::convert` does not write.

