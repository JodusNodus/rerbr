# Assetto Corsa cars as NGP packs (experimental, proof of concept)

`crates/rbr-ac-cars`, CLI `rbr-ac-cars inspect|acd-check|convert|spec CAR_DIR`, `pack SPEC.json` (the car spec, "Car spec" below). Reads a car of the player's own AC install in
place into the v2 core (`spec::to_core`/`from_car_dir`); `rbr_ngp_car::fill_ngp` then fills its `ngp` namespace from
the installed pack nearest it, and `convert` writes that pack (`common.lsp`, `<surface>.lsp`, `r_<surface>.lsp`,
`setups/d_<surface>.lsp`) for `--car-pack` to run. (2026-12-10: the fill, the peer corpus and the strut fit live in
`rbr-ngp-car`; this crate only imports AC data to the core. The median-of-seven converter is gone.) Physics only: the model is a donor's (`--car-model`). Tyre grip stays NGP's (user 2026-12-09: take
the tyres from NGP and the brush, import none).

## Reading the data

- `data.acd`: entries `{i32 name length, name, i32 size, size x u32 (low byte)}`, an optional `-1111` header. A plain byte
  is the stored byte less the key's byte at the same position (the key repeating per entry). The key is eight numbers
  from the car folder's name (`acd::key_from_name`, the algorithm of rustyAC's `acd.rs`, MIT OR Apache-2.0, ported from
  the game). Decrypted in memory only; nothing is written (user 2026-12-09: unpacked folders first, `.acd` in memory).
- Both copies present: the game reads the archive. Of 5 such cars compared, 4 differed in 1 to 2 files (`car.ini` of
  `ksk_nissan_skyline_r32_rm`, `ai.ini`, `proview_nodes.ini`): the folder can be stale, so `CarData::open` takes the
  archive by default. Test `archives_decrypt_to_the_folders_they_were_packed_from` (`AC_ROOT`).
- The user's install, 434 cars, survey 2026-12-09 (`examples/survey`, every folder converted without a donor): 431 convert.
  Before: 304 (88 had no peers for their gear count, 33 had a suspension type other than `STRUT`/`DWB`, 7 archives did not
  decrypt, 2 Ferraris have no data at all, 1 `STEER_LOCK`). Now refused: the two Ferraris (`ks_ferrari_488_gt3_2020`,
  `ks_ferrari_488_challenge_evo`: no `data` folder, no `data.acd`) and `hk51_traffic_tesla_model3` (one gear).
- The six archives that "did not decrypt" (`Ford_Fiesta_Rally2`, `bmw_m3_gt2_V12_Swap`, `jr_toyota_ae86_trueno_N2_`, `M2_Competition_mlz`,
  `YSG_M3_G81`, `Traffic_Tourer_bike`) decrypt under the lower-cased folder name (`ford_fiesta_rally2`...): AC keys the archive with
  the lower-case name (the folder was only never tried that way; no other name, `ui_car.json` or a `.kn5`'s, opens any of them).
  A folder whose archive opens under neither spelling is refused with "the archive belongs to a differently named folder"
  (none in this install).
- `STEER_LOCK=396 (2.2)` (`jvs_mitsubishi_evo6_tme`): the game reads the leading number, a trailing comment does not make
  the key missing (`Ini::f64` takes the first token). A car with no `STEER_LOCK` at all keeps the baseline's lock, with a note.
- Suspension types other than `STRUT`/`DWB` (`AXLE` live axle, `ML` multilink, `COSMIC` rigid-body joints) read as
  `SuspensionKind::Other` (`Axle::type_name`): track, hub mass, static camber, toe, and where the section has them
  `SPRING_RATE`, `DAMP_BUMP`, `DAMP_REBOUND` (`AXLE` and `ML` do). A `COSMIC` axle has no wheel rate: its spring and damper are
  `<AXLE>_COILOVER_0` / `_DAMPER_0` sections of a corner spring on a body, read (`RATE`, `DAMP_*`) only where the body is the hub
  or the live axle (a lever to a wishbone has an unknown ratio; tables from `DAMPER_LUTS` are not read), else `None` and the
  baseline's spring and damping stay, with a note. The linkage of these types is not read; their axle takes the baseline's
  geometry (the "kept" path, "Suspension geometry"). 33 cars: 16 `AXLE` rears, 14 `COSMIC` fronts, 3 `ML` rears.
- `power.lut` is torque (N·m) by rpm. A turbo's boost is `MAX_BOOST x (rpm / REFERENCE_RPM)^GAMMA` capped at
  `MAX_BOOST`, and torque `x (1 + boost)` (`AcCar::wot_torque`; AC's lag is not modelled).
- AC's mass properties are its body's, the mass without the hubs: `CG_LOCATION` of the wheelbase ahead of the rear axle,
  `BASEY` under the wheel centres (negative: over them), `INERTIA` a box `[width, height, length]` about it, `I = m/12
  (a^2 + b^2)`. The core states the whole car's, so the hubs are added at the wheel centres (`spec.rs` `whole_body`).
  Read as the whole car's, the physical car took the hubs off twice and light cars diverged at rest. Over 432 cars the
  body's centre is 0.46 m up (median; 0.27-0.74), and the static springs hold the wheels within 1 mm (median) of the
  design pose `BASEY` is stated at.

## Conversion by donor (`convert`)

2026-12-10: a donor is now the fill with the donor as its one prefiltered peer (`load_peers` on the donor folder),
the core filled onto it; the donor path's gear-count and drive-layout refusals are kept at the CLI. The importer is
the full one (derived discs, engine size and measured frontal area are written), where the old donor path used
`to_spec` alone and kept the donor's: drag is the same either way (`CdA` over the area, see "Car spec").

The donor is a pack of an NGP car with the car's drive layout (`Features_NGP` low nibble 4, 5, 6 or 7) and gear count
(`Gears` = gears + 2); anything else is refused (the donor-free baseline below has no such limit, up to 8 gears). Set from the AC car: mass, inertia, centre of gravity y (wheelbase x
front weight, as the donor's 62 % of 2.53 m), wheelbase (front axle points move), `EffWheelRadius`, steering lock
(turns = degrees / 360), drag area, the 16-knot torque table and `MaxTorque_NGP` (the donor's ratio of table to
`MaxTorque_NGP` kept), idle, rev limit and the shift points scaled with it, engine inertia, gear and final-drive tooth
counts, hub masses, tyre dimensions, spring rates, slow bump and rebound damping, static camber. Kept from the donor:
thermal and wear data, brake pressures and discs, differentials, roll bars, hinge geometry, bump stops, downforce, tyre
grip, lights, body parts.

- Gears: ratio = `Gear / Pinion` (pinions 10 to 30). The final drive is a slot (9 in the packs; `Gear / Pinion`, 1:1 in the
  R2, 3.44 in the Focus WRC) in series with the drop gear's, whose ratio is `Pinion / Gear` (R2 53/12): the drop gear is
  solved as final drive over the final slot. Written the wrong way round it gave 0 km/h (engine on the limiter).
- Gear slots (`gears.rs`, `convert::write_gear_rows|write_gear_ids|write_shift_tables`; the same for 2 to 8 gears). NGP's
  options list slots `GearList00..` (0 to 12 in every pack); `Gears` (= `NumberOfGears` of `common.lsp`) = gears + 2 setup rows
  `GearId0..` each name a slot, in order reverse (slot 1), neutral (slot 2, empty), the gears from slot 3; `FinalDriveId` and
  `DropGearId` name the other two, `FinalDriveOptionsMin/Max` and `DropGearOptionsMin/Max` the slots the setup menu offers
  (`rbr_physics::engine_driveline::layout::setup::select_gear_rows` copies the named rows into the setup, as many as `Gears`;
  `lsp_keys.rs`: `GearId8/9` and `Gear8/9Upshift/Downshift` exist in the game's key table, unused by retail). The setup holds
  10 rows and the VCU's shift tables 10 (`vcu::layout::GEARS`), so **at most 8 gears**: more, or fewer than 2, is refused. All 42
  packs: rows `1..=Gears`, final drive 9, drop gear 10, 11 or 12 (setup `DropGearId` 10 in 16 of the 304 donor-free packs, 11 in
  288). Up to 6 gears the rows end at slot 8 and the final drive and drop gear keep the baseline's slots, written **where the
  setup's ids point** (the code wrote slot 11 whatever `DropGearId` said: 16 cars had AC's final drive in a slot the setup did
  not use). With 7 or 8 gears the rows reach slot 9 and 10, so the final drive moves to slot `Gears + 1` (1:1, 25/25), the drop
  gear (carrying the whole final ratio) to `Gears + 2` (10 and 11, or 11 and 12), the setup's ids and the options' ranges to
  those slots. The shift tables (`Gear<g>Upshift/Downshift`, `g` = row, 2 first): up rows 2 to `gears`, down rows 3 to `gears + 1`
  (the top gear does not shift up, first not down); the baseline's nonzero values laid on the new count by position (the ends stay),
  scaled by the new limiter over the old, rows 8 and 9 added as keys when needed (`Lsp::insert_after`). The old code scaled rows 0 to 6
  only, so the top gear's downshift (row 7 of a 6-gear car) kept the donor's rpm: fixed.
- Evidence (headless drive, stage 568 straight, flat out, a build with the autopilot's `TOP_GEAR` raised to 9 (scratch, not
  committed): `rbr-standalone`'s autopilot never selects row 8 or 9, `TOP_GEAR = 7`): `bmw_m3_e92` (7 gears) reaches row 8, the top
  gear, 58.5 m/s; `ysg_audi_s3` (7 gears) row 8 at 61.6 m/s (limiter in top 63.8); `ysg_golf_r` (8 gears) row 9, 72.7 m/s. With the
  stock autopilot a 7-gear car stops at row 7 (6th gear). 4-gear `j8_shelby_gt500_67` reaches row 5 (its top) at 40.9 m/s on 504.
- NGP's `Tq00..Tq95` in `r_*.lsp` are N·m at 0, 500 ... 9500 rpm.

## Without a donor: the fill (`rbr_ngp_car::fill_ngp`, `load_peers`)

2026-12-10: the median-of-seven baseline is gone; everything runs on the single nearest installed pack. Peers are
loaded once per process from the folders given (`--corpus DIR`, default `$RBR_RSF/rsfdata/cars`; 42 packs read here;
never written to), and the fill takes the pack nearest the core: its drive layout and gear count (or the nearest
count: 4 gears take the 5-gear cars, 7 and 8 the 6-gear ones; the gear rows are laid out for the car afterwards,
"Gear slots"), then nearest in log mass and log power. The core's values and the encodings the slot table does not
own are written into that pack's text, it is imported through the slot table, and the source core is overlaid where
the import could not claim a value. `--exclude NAME` drops a car from the population (leave-one-out), `--every N`
keeps every Nth (the dependence test).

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
- Centre diff: the reference's centre lock may be 0 with no map to scale, and
  NGP's viscous or locked centre diff with lock 0 is open: the slipping axle takes the torque. Focus 2001 (Features
  21847, centre type 5): front wheels at 40 m/s surface speed at 0.7 m/s, rears still, 0-100 18.7 s; with `_00` 0.9 it
  is 10.5 s (peak 42 -> 52 m/s). The lock now goes in `CenterDiff{Throttle,Brake}_00` when there is no map to scale,
  and AC's preload counts as `preload / peak torque` on top of the lock (folded into the core's centre lock by
  `spec::centre_lock` at import): Polo and DS3 WRC have lock 0
  and a 500 N·m preload (a locked diff), both 15.9 / 15.5 s -> 10.4 s.
- Top mounts: `vecTopMount00..07` and `nTopMountPositions` (`r_*.lsp`) are geometry keys, taken whole from the nearest
  car like the joints (they were the median of the peers', mixed with one car's joints); a front kept from the
  baseline shifts them with the wheelbase like the joints. Gr.A E30 (both axles refused): the car drifted off the
  line with 0.5 steering held and left the road at 28.7 m/s; the baseline's own tarmac.lsp in its place gave 40.3
  m/s, now 43.4 m/s, 0-100 15.0 -> 13.4 s (NGP E30 12.6 s, 42.4 m/s).
- Differentials: an axle's `<Axle>DiffThrottle_00` and `Brake_00` (setup `VehicleControlUnit`) take AC's power and coast
  lock; the centre diff's 11-knot maps keep their shape with AC's lock as the top. Not checked against handling.
  An `AWD2` front diff is open (`0/0/0` in the spec): AC reads `[AWD2] FRONT_DIFF_*` and never uses them (the fronts
  are open on a massless carrier). `zl_nissan_skyline_r34` before/after: `FrontDiffThrottle/Brake_00` 0.5/0.03 -> 0/0,
  stage 504 (12000 steps): 0-100 11.00 -> 10.98 s, peak 46.1 m/s unchanged.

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

Pace fixes (2026-12-09, same drive, release build): no donor, the installed corpus.

| Car | 0-70 km/h | 0-100 km/h | Peak | Before (0-100, peak) |
| --- | --- | --- | --- | --- |
| WRC Ford Focus 2001 | 9.41 s | 10.48 s | 52.0 m/s | 18.7 s, 42.4 |
| rl VW Polo WRC 2015 | 9.19 s | 10.36 s | 49.2 m/s | 15.9 s |
| rl DS3 WRC 2015 | 9.19 s | 10.32 s | 50.0 m/s | 15.5 s |
| rl Ford Fiesta WRC | 9.27 s | 10.68 s | 46.9 m/s | 14.8 s |
| soll BMW M3 E30 Gr.A rally | 11.33 s | 13.41 s | 43.4 m/s | 14.98 s, 28.7 |
| hdt Yaris WRC | 10.83 s | 12.49 s | 44.7 m/s | same |
| asg Fabia WRC 2005 | 9.40 s | 11.09 s | 45.5 m/s | 11.11 s |
| ks Celica ST185 | 9.59 s | 11.29 s | 45.7 m/s | 11.11 s (lock 0.6 without the preload) |
| R2 Fiesta 2020, NGP R2 left out | 12.20 s | 15.36 s | 35.2 m/s (path) | 15.41 s |

Smoke drive of the 24 rally cars that read: all reach 0-100 in 10.3-15 s now (the E30 and Focus fixed above). They are
checks that a pack drives, not that it is right.

Survey drives 2026-12-09 after the gear, axle and rack changes and the merge of the pace branch (504 flat out, release build, stand-in model;
0-100 km/h with the start wait; headless; one drive each):

| Car (kind) | 0-100 km/h | Peak |
| --- | --- | --- |
| `j8_shelby_gt500_67` (4 gears, COSMIC front) | 14.2 s | 40.9 m/s |
| `citroen2cv_70_stock` (4 gears, 29 hp) | - (0-70 27.5 s) | 23.7 m/s |
| `ks_abarth_595ss` (4 gears, turbo RWD) | - (0-70 21.0 s; 7.8 m/s before the pace branch) | 25.6 m/s |
| `bmw_m3_e92`, `hk51_traffic_mercedes_a45_amg`, `ysg_audi_s3` (7 gears) | 13.7, 12.5, 11.1 s | 41.5, 44.9, 46.0 m/s |
| `ysg_golf_r` (8 gears, AWD) | does not move (1.6 m/s); 32.8 s, 41.1 m/s without the top-mount keys below; 568: 13.0 s, 72.7 m/s | |
| `ks_ford_escort_mk1`, `ks_toyota_ae86`, `j8_toyota_ae86_levin` (AXLE rear) | 14.6, 17.7, 17.4 s | 41.0, 36.9, 36.9 m/s |
| `hsrc_subaru_gc8` (COSMIC, AWD) | 17.8 s (11.4 s without the top-mount keys below) | 47.0 m/s |
| `lk_nissan_180sx_96` (COSMIC), `fw_cupra_tcr_2024` (ML rear, 7 gears) | 14.6, 13.7 s | 41.1, 44.1 m/s |
| `Ford_Fiesta_Rally2` (archive now decrypts) | 11.3 s | 45.2 m/s |
| `R2_ford_fiesta_2020` (drop gear slot fixed) | 15.3 s | 40.1 m/s |
| unchanged rally cars `av_ford_puma_rally1`, `hdt_wdt_toyota_yaris_wrc`, `ks_audi_sport_quattro_rally`, `r2_ford_fiesta_rally3`, `rfc_renault_clio_rally3`, `ford_sierra_cosworth_rs500_rally` | 10.6, 12.5, 10.4, 13.6, 11.0, 13.0 s | 50.2, 44.7, 54.5, 41.2, 45.5, 45.3 m/s |

Resolved (2026-12-09): the nine top-mount keys were not the fault. The peers all hold the same top-mount keys (front 7 positions,
rear 0), so nothing mixed. The cause was the drivetrain: `ysg_golf_r` is `AWD` with only `[DIFFERENTIAL]` in `drivetrain.ini`, no
centre-diff data was read, and the baseline's centre diff was the median across peers of different diff types (`Features_NGP`, the
type bitfield, medianed to a type no peer has; the centre lock 0): open, so all torque went to the spinning front axle (rears 0
rad/s, 1.6 m/s). The top-mount keys had only perturbed a knife edge (the rear's axle inclination +-0.005 alone gave stuck, 32.9 s or
15-17 s). Fixed by what the files say, not by borrowing `[DIFFERENTIAL]` (AC's AWD cars keep their diffs in `[AWD]`): (1) the
drivetrain type's keys (`Features_NGP`, `CenterDiff*`, `CenterSpeedMap*`, `FrontDiff*`, `RearDiff*`, `DiffMapLock*`) come whole from
the nearest peer (`synth::drivetrain_key`); (2) a car with no centre data of its own (only `[DIFFERENTIAL]`: Golf R, Audi S3 2008,
Fiesta Rally3, 5 of the 99 AWD cars with `uksm_volkwagen_golf_r_75` and `vipmute_boosteduk_m240i`) keeps the nearest peer's centre
diff, with a Report note; Golf R 1.6 -> 54.3 m/s, 10.4 s 0-100. (3) `TYPE=AWD2` cars (the GT-R family: `[AWD]` is a zero placeholder,
the data is in `[AWD2]`) were read as open: now `[AWD2]` front and rear diffs, the centre a clutch pack of `CENTRE_MAX_TORQUE`
N·m (a diff's preload equivalent, `centre_locks`): `zl_nissan_skyline_r34` 1.5 m/s -> 46.5, `gmp_bnr34_the_inevitable` 17.9 -> 10.1 s,
`hk51_traffic_vw_golf_r` 14.0 -> 10.6 s. `FRONT_SHARE` is mapped (`ngp_adapter::write_torque_split`): an AWD car that
states one becomes drivetrain type 7 with `TorqueSplit_NGP` = `100 x (1 - front_share)` (the rear axle's percent;
types 6 and 7 otherwise share their init branches, and only type 7 reads the split, splitting the drive term
`(1 - split)` front, `split` rear). An AWD2 car's placeholder share is not read. Before/after (stage 504, 12000
steps): `hsrc_subaru_gc8` (share 35, peer type 6) Features 16950 -> 16951, `TorqueSplit_NGP` 65 added, 0-100
12.36 -> 11.57 s, peak 44.5 -> 46.7 m/s; `rl_lancia_delta_s4_gravel` (share 35) the same keys, 0-100 10.83 s and peak
45.6 m/s unchanged to 2 dp (the trace differs); the share-50 cars (`ks_toyota_celica_st185_gravel`,
`hdt_wdt_toyota_yaris_wrc`) drive bit-identical, as a 50 split must. Still slow: `j8_nissan_r32_vspec_2` (16.36 s here)
— an AWD2 car, so not the share: its centre coupling (ramp 1000, max 2055.5 N·m) maps to a clamped lock 1, which is
not the coupling. `hsrc_subaru_gc8` (COSMIC, AWD, front share 35) is
a knife edge too: its launch yaws (beta -0.9 rad) and the autopilot recovers late; inclination +-0.01 on either axle gives 11.1 to
18.5 s (12.8 s now), its peak (46-47 m/s) is stable. The coherent-group rule is also strict now (`synth::merge`): all `COHERENT` keys of
a wheel's blocks, and `SteeringRackRatio`, come from the one nearest car that has the block, absences included.

Survey diff against the packs before: of the 304 that converted, 104 are byte-identical; the other 200 differ only in `Gear7Downshift` (184: the
top gear's downshift of 6-gear cars, now scaled), `GearList10/11` (16 cars with `DropGearId` 10), `SteeringRackRatio` (34 cars with a kept front axle).

## Suspension geometry (`rbr_ngp_car::geometry`, `linkage`; `examples/geometry_check|geometry_survey|geometry_patch`)

2026-12-10: the fit lives in `rbr-ngp-car` and reads the core's hardpoints (`axle_geometry`, `ac_rest` over a
`Car`); its outputs are NGP strut keys the fill writes.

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
  by more than 0.05 rad or lie beyond 0.4 rad, or any `AXLE`, `ML`, `COSMIC` axle: `axle_geometry` refuses it by type) keeps the baseline's geometry; its inclination is solved for AC's static
  camber at the default travel, its spring length rebuilt for AC's load and rate there, and the ranges set around it; if
  the camber does not settle the axle's springs and camber stay the baseline's. A note names each.
- Check runs of the pieces: R2 front keys and `SpringLength` on the converted R2 donor pack, rear the donor's, rack ratio
  -0.038: 504 flat-out peak 40.0 m/s, 0-70 11.97 s, 0-100 15.18 s (NGP R2 40.4 / 12.56 / 15.70, the converted pack on the
  donor's own geometry 40.0 / 12.14 / 15.36); the circle on map 85 held 0.76-0.96 g at 17-20 m/s against 0.83-0.85. Zeroing
  `vecPosOffset_NGP` leaves that 504 drive's trace byte-identical.

## Provenance and dependence on the installed packs (2026-12-09; superseded 2026-12-10)

The per-key pack provenance (`provenance.rs`) is gone with the median path: a filled car's provenance is per core
field, in its `provenance` map (the importer's marks, then the fill's), and `convert --provenance` prints that.
The dependence test below (`examples/dependence`, rewritten) now fills the core three ways and counts the exported
pack keys that differ; the core is identical in the three by construction.

Every key of a pack without a donor has a source (`provenance.rs`, `Report::provenance`, `convert ... --provenance` prints the table and
the `nearest`/`median` keys by file and block): `ac` (an AC value in NGP's unit), `derived` (computed from AC values: geometry, spring
length, brake pressures, gear rows, torque shape, inertia, centre-diff scaling), `nearest` (whole from the nearest peer), `median`,
`common` (identical in every peer that has it). What `apply` writes is `ac`/`derived` (`provenance::is_derived` by key name); the rest is
what the merge recorded. Keys per file (ac / derived / nearest / median / common), R2 Fiesta 2020 before and after the mappings below (counts taken before the drivetrain-type rule, which moves a few `median` keys to `nearest`):

| Car | ac | derived | nearest | median | common | total |
| --- | --- | --- | --- | --- | --- | --- |
| R2_ford_fiesta_2020, before | 151 | 344 | 96 | 581 | 1419 | 2591 |
| R2_ford_fiesta_2020, after | 202 | 344 | 96 | 533 | 1416 | 2591 |
| hdt_wdt_toyota_yaris_wrc, after | 207 | 452 | 102 | 583 | 1310 | 2654 |
| ks_ford_escort_mk1, after | 194 | 344 | 132 | 184 | 1734 | 2588 |

R2 after, by file: `common.lsp` 22/29/0/44/197, `tarmac.lsp` (gravel, snow alike) 8/41/8/22/85, `r_tarmac.lsp` 25/39/16/130/140,
`setups/d_tarmac.lsp` 27/25/8/13/186. The R2's `median`/`nearest` keys (the other two cars: the same families, 109 / 169 / 79
distinct key names on tarmac, `--provenance` lists them): `common.lsp` the engine's thermal and size keys (`EngineType_NGP`,
`CylinderVolume_NGP`, `InletPipeArea_NGP`, radiator and coolant, `EngineMass_NGP`, `TorqueCut_NGP`), the brake discs (`BrakeMass`,
`BrakeConvFtr`, `BrakeRadiusEff`, `BrakePlateArea`, `BrakeVentArea`, `BrakePistonArea` per wheel), `GearBoxInertiaIn`, `FrontArea`, the
hinged body parts' hinge points; `tarmac.lsp` `Tyre/Performance_NGP`, `DampingBumpRubber`, `BumpStopRebound_NGP` and the nearest's
`WishboneLength`, `vecJointMount_VF`, `vecSteeringMount_VF`, `vecPosOffset_NGP`; `r_*.lsp` the options' ranges and steps (spring,
damper, roll bar, platform height, diff map, brake areas, `Features_NGP`, `BrakeCoefficient_NGP`, the unused gear slots) and the
nearest's top mount, joints and `SteeringSign`; setups the helper springs, the bump stop damping and `FrontDiffMaxTorque`, the
nearest's `HelperSpringLength`, `SteeringRodLength`, `StrutPlatformHeight` of a kept axle.

Mapped from AC's data (`convert::write_dynamics`, `car::aero_downforce`; a missing AC section keeps the peers' value, with a note):

- Anti-roll bars: `[ARB] FRONT|REAR` (N/m) to `Front|RearRollBarStiffness` (setup `Car`), the option range widened to hold it. NGP's bar
  force is `stiffness x (travel_1 - travel_2)` (`car_body::roll_bars`), AC's unit is the same N/m: taken 1:1, not checked against
  handling (the motion ratio of the strut differs from the wheel's).
- Bump stops: `BUMP_STOP_RATE` (N/m) to the rubber's `BumpRubberStiffness` (`tarmac.lsp`, per wheel) and to NGP 7's
  `BumpStopStiffnessFront|Rear_NGP` where the pack has it (range widened). Left: `BUMPSTOP_UP/DN`, `PACKER_RANGE` (travels from a
  datum NGP's `InnerBumpRubberPos` does not share), the bump stop damping (AC has none).
- Fast damping: `DAMP_FAST_BUMP` and `_BUMPTHRESHOLD` to the damper's `DampingBumpHighSpeed` and `BumpHighSpeedBreak`,
  `DAMP_FAST_REBOUND` and threshold to `HighSpeedDampingRebound` and `HighSpeedBreakRebound{Front,Rear}_NGP` (where the pack has them).
  Both are m/s and N s/m; in NGP the high-speed damping replaces the slow one above the break speed (`spring_damper::bump_stop::latch`),
  as in AC.
- Downforce: each wing's `0.5 rho v^2 CL chord span` at 150 km/h and sea-level density (NGP's reference, `car_body::downforce`), CL from
  the wing's table at its own `ANGLE` times `CL_GAIN`, shared between the axles by the wing's `POSITION` z from the centre of gravity,
  not below 0, to `FrontDownforce_NGP` and `RearDownforce_NGP`. Left out: the ground-height table, the zone factors.
  A downforce key the reference pack lacks is added (`ngp_adapter::write_downforce`): it was written only where the pack
  had it, so a peer with no `FrontDownforce_NGP` lost the car's front downforce — the E30's 169 N of 358 N, about half.
  After: `soll_bmw_m3_e30_gra_rally` front 169 N added (total 189 -> 358 N), stage 504 0-100 13.50 -> 13.40 s, peak
  39.2 -> 39.5 m/s; `rl_lancia_delta_s4_gravel` front 157 N added (469 -> 626 N), 0-100 and peak unchanged.
- Left, no counterpart or no verified one: the clutch (`[CLUTCH] MAX_TORQUE`: NGP has no clutch capacity key, only the launch help),
  gearshift times (`CHANGE_UP/DN_TIME`, autoclutch: NGP's `ShiftLatency_NGP` and gear actuator times are not read by the port, so their
  meaning is unverified), engine braking (`[COAST_REF]`: NGP's engine friction comes from its thermal model's coefficients), brake
  discs (`brakes.ini` gives torque only: no disc size), the centre diff's maps (`FRONT_SHARE` is mapped as a type 7
  `TorqueSplit_NGP`, above). The clutch, the shift times, the gearbox kind, the tyre's `RATE`, the road-wheel lock and the
  front steering axis are in the core since `physics/car-spec-fields` (`notes/car-model.md` "Optional fields after v5"),
  read by our car, not written to the pack.

Dependence test: each car converted against the full corpus (42 packs), the full one minus the peers it chose (`--exclude` per name:
2 to 7 packs gone, the rest of the layout's cars left), and every third pack (`--every 3`); same headless drive (504 flat out, release
build). Changed keys: key lines (key and value) of all ten files that differ from the full-corpus pack (the larger of the two sides'
differences), of about 2600 per pack.

| Car | Full: 0-100, peak | Minus its peers | Every third | Keys changed (minus peers / every third) |
| --- | --- | --- | --- | --- |
| R2_ford_fiesta_2020 | 15.7 s, 39.9 | 15.0 s, 40.3 | 15.2 s, 40.2 | 409 / 406 |
| hdt_wdt_toyota_yaris_wrc | 12.6 s, 44.0 | 14.2 s, 42.4 | 12.2 s, 44.5 | 457 / 321 |
| asg_skoda_fabia_wrc_2005 | 11.1 s, 45.4 | 11.0 s, 45.4 | 11.0 s, 45.6 | 797 / 566 |
| ks_toyota_celica_st185 | 11.3 s, 45.0 | 11.0 s, 45.1 | 11.2 s, 45.2 | 631 / 384 |
| soll_bmw_m3_e30_gra_rally | 13.6 s, 43.4 | 14.2 s, 42.9 | 13.2 s, 44.6 | 573 / 425 |
| ks_ford_escort_mk1 | 14.7 s, 41.4 | 13.8 s, 41.9 | 14.8 s, 41.3 | 521 / 344 |
| WRC_Ford_Focus_2001 | 10.5 s, 51.8 | 10.5 s, 51.7 | 10.5 s, 52.0 | 618 / 364 |
| bmw_m3_e92 | 13.6 s, 41.4 | 13.5 s, 41.8 | 13.5 s, 42.5 | 496 / 184 |

About 7 to 30 % of the keys differ between corpora; peaks stay within 4 % and times within 1 s (the Yaris 12.5 to 14.2 s, the E30 13.2
to 14.2 s; launches are knife edges, see the Golf and GC8 above, so single times are about +-1 s). NGP R2 (0-70 12.56 s, 0-100 15.70 s)
against the AC R2 converted with `--exclude Fiesta_R2` (NGP R2 only gone): 12.5 s, 15.7 s (-0.5 %, 0 %); with all its seven peers gone 12.0
s, 15.0 s (-4 %). Survey 2026-12-09 after all of the above: 431 convert, the same cars as before.

## Car spec (`crates/rbr-car-spec`, `spec.rs`; `rbr-ac-cars spec CAR --out FILE.json`, `pack SPEC.json --out DIR`)

2026-12-10: the importer writes the version 2 core directly (`spec::to_core`, AC's values; `from_car_dir` adds the
derived groups and the measured frontal area), and `rbr_ngp_car::fill_ngp` fills its `ngp` namespace from the
nearest installed pack. There is no v1 intermediate any more (v1 files still read by upgrade, `Car::from_v1`, which
now fills the new fields too). The paragraphs below are the v1 adapter's record; where they say the v2 file has no
field for a thing (tyre width/rim, discs, engine size, brake torque, steering ratio, static camber, hardpoints),
the core now has it (below), and `toe_out` is dropped (the toe comes from the geometry).

The project is moving off NGP, so a car is described once, by what it physically **is**, and a separate adapter makes the pack the
physics runs today: AC car -> core (`spec::to_core`, `from_car_dir`) -> filled pack (`fill_ngp`); `convert CAR` does both.
`spec CAR --out FILE.json` writes the version 2 car filled (the file the physics runs with
`--car-spec FILE --car-model PATH`), and `pack SPEC.json --out DIR` exports a version 2 car back to its pack
(`rbr_ngp_car::export`). The spec is readable JSON (serde, floats round-trip exactly:
`float_roundtrip`), SI units (angles in degrees where a field says so), no NGP names or limits in the core: nothing about
slots, tooth counts, `Features`, option ranges (those are the `ngp` namespace's, verbatim).

- Frame (ours, in `rbr-car-spec`'s doc): right-handed, `x` forward, `y` left, `z` up, origin on the ground on the centre plane under the rear
  axle's centre line (front axle at `x = wheelbase`); an axle's hardpoints are the left wheel's, the right is the mirror. AC point `p`
  (relative to the wheel centre, `x` toward the car's centre, `y` up, `z` forward) of an axle at `axle_x` with track `t`, tyre radius `r`: `[axle_x + p.z, t/2 - p.x, r + p.y]`
  (`spec::point`); NGP's `_VF` is `[side * y, -x, ground_z + z]` (`geometry::map_point`).
- Fields: `body` (mass, inertia `[roll, pitch, yaw]`, `cg_x` ahead of the rear axle, wheelbase, drag area, frontal area?), per axle (`kind`:
  strut / double wishbone / live axle / other, `kind_name`, hardpoints (lower pivots and ball joint, upper arm?, strut?, track rod), track, spring rate?,
  slow bump and rebound damping?, fast stages?, anti-roll bar?, bump stop rate?, spring free length and helper spring
  (lengths and rate)?, bump/droop stop positions and bump-rubber rate/damping?, static camber, toe, hub mass, tyre width/radius/rim radius), `tyre_model` (`ngp`, `brush`),
  `engine` (torque curve with boost, idle, limit, inertia, displacement?, mass?), `driveline` (layout, gear ratios, reverse, final drive, diffs by position with power/coast lock
  and preload, AWD front share?), `brakes` (max torque, front share, handbrake torque, disc radius? and mass? per axle), `aero` (downforce front/rear at a reference speed?), `steering` (lock at the wheel?, ratio?).
  `?` = optional: where unset the adapter keeps the reference pack's value and says so. A live-axle or other axle has no hardpoints: the adapter keeps the reference's block for it (a note), as before.
  `awd_front_share` is recorded (clamped to 0 to 1; an AWD2 placeholder share is dropped) as the core's
  `driveline.rear_torque_split` (1 - front share, settable by a source) and mapped to a type 7
  `TorqueSplit_NGP` by the fill (above); `toe_out` is dropped (the toe comes from the geometry).
- The fill (`rbr_ngp_car::fill`, written over a copy of one reference pack). **The reference** is the installed pack nearest the core: its drive layout, gear
  count (or the nearest count), then nearest in log mass and log power. Every NGP-only constant comes from that one car, the coherent groups (geometry,
  drivetrain type, steering rack) trivially with them. R2 with the NGP R2 left out: Twingo R1 (98 kW, 1230 kg) for the AC R2's 113 kW, 1130 kg; Yaris: Focus WRC 2006. The geometry fit
  (`rbr_ngp_car::geometry`) sits on the fill's side: it reads the core's hardpoints and its outputs are NGP strut keys. The median-of-seven path (`convert --median`, the launcher's old `add`) is
  removed (2026-12-10): `convert --median` is refused, and `add` fills from the single nearest peer like everything else.
- Derived groups (`rbr_car_spec::derive`; each constant and its evidence is in the doc comment). Where AC is silent:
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
- Provenance (`convert --provenance`, `pack --provenance`; `provenance.rs`): `spec` (a spec field, in NGP's unit), `derived` (computed from spec fields alone: the geometry fit, gear rows, torque shape, disc keys, Cd), `ngp-constant` (from the
  reference pack: carried over, or computed with a value of the reference in it, tagged `[computed]`: brake pressures, spring free length, the shift points scaled to the limit, the centre diff's map under the spec's lock, `MaxTorque_NGP`, the tyre's sidewall, a kept axle's inclination, the hub point (the reference tyre's `HubOffset_NGP`), the final-drive
  slots, option ranges widened to hold a spec value). No `median` left in this path. R2 (NGP R2 left out): 2534 keys, 204 spec, 282 derived, 2048 ngp-constant (76 computed); Yaris 2666: 228, 426, 2012 (112). ngp-constant by family, R2 | Yaris: setup vehicle control unit (diff maps, thresholds)
  528 | 522; option ranges of the dampers and springs 288 | 288; of the wheel geometry 276 | 282; of drive, diff, gears, engine, car 273 | 306; wheel geometry and flags of a kept axle (hinge, signs, top mounts) 216 | 144; hinged and mounted body parts 124 | 124; spring/damper rubber, droop, helper 96 | 96;
  tyre (grip, thermal, hub offset) 60 | 60; other kept setup values 51 | 39; drive (brake pads, clutch, diffs) 42 | 46; tyre option ranges 36 | 36; engine (thermal, intake, friction) 35 | 35; control unit 16 | 16; other 7 | 18. The listing by file and block is `--provenance`'s second table.
- Version 2 file (`spec::car_from_spec`): the adapted pack imported through `rbr_ngp_car` — the one pack<->core mapping
  (`slots`) — so the `ngp` namespace is the adapted files verbatim with a hole where the core owns a value, and the core is the
  adapter's values claimed back. Provenance is in the file: `Source::Ac` for a value AC states, `Source::Derived(rule)` for one
  computed from AC's (box inertia, the torque curve on 16 knots scaled by the reference's `MaxTorque` ratio, brake pressures
  solved at the reference's pad/area/radius, a fitted axle's strut geometry, a kept axle's camber-solved inclination, the
  centre diff's lock with its preload as a share of peak torque, `CdA/A`, the outline's frontal area, the wing downforce),
  and the file's `source: guess` for everything the reference supplied — which is how the namespace's NGP-only values are
  marked: v2 has no per-file provenance inside a namespace, so the guess is the file's. Left at guess on purpose: pad friction
  and piston areas, the diffs' preload floors (`*DiffMaxTorque` the adapter does not write), driveline efficiency and gearbox
  inertias, shift times, setup ranges, a kept axle's geometry. AC tyre-model values are not read at all (user decision): only
  the tyre's size (width, radius, rim) comes from AC; grip, thermal and slip behaviour stay the reference's (guess), for the
  NGP tyre or the brush. Not verified: a v2 field for tyre width/rim, disc mass, engine displacement/mass or DWB hardpoints
  (v2 has none; they reach the car only as the derived radius, the namespace's thermal keys and the fitted strut, as in `from_v1`).
  The v2 `steering.steering_wheel_lock_rad` is the steering wheel's lock angle in radians (main's rename of the
  turns-holding `road_wheel_lock_rad`; the slot converts `MaxSteeringLock` turns to it).
  Survey (`examples/survey --spec`, init trees built on all three surfaces): 431 of 434, the same three refusals as packs.
  Drives (`--car-spec` against `--car-pack`, same model, 12000 steps, traces compared): all ten pack/spec pairs below are
  bit-identical under `--physics ngp`; under `--physics experimental` (brush tyre, engine model, the profile's aero) every
  car also runs (0-70 / 0-100 / peak):

  | Car (reference) | 504 ngp | 504 experimental | 568 ngp | 568 experimental |
  | --- | --- | --- | --- | --- |
  | Celica ST185 gravel (Clio Rally3) | 9.68 / 11.37 s, 44.0 | 9.73 / 11.33 s, 44.2 | 9.23 / 10.85 s, 46.7 | 9.21 / 10.70 s, 47.2 |
  | M3 E30 Gr.A (NGP E30) | 11.37 / 13.40 s, 39.5 | 11.99 / 13.88 s, 39.3 | 10.77 / 12.62 s, 41.4 | 10.92 / 13.19 s, 39.6 |
  | GR Yaris Rally1 (Focus WRC 2006) | 10.94 / 12.59 s, 40.5 | 10.54 / 12.17 s, 41.7 | 10.59 / 12.13 s, 42.2 | 10.20 / 11.71 s, 43.5 |
  | Delta S4 gravel (Audi Quattro A2) | 9.36 / 10.83 s, 45.6 | 9.39 / 10.87 s, 45.8 | 9.18 / 10.57 s, 47.2 | 9.31 / 10.69 s, 47.4 |
  | Escort Mk2 (NGP E30) | 11.24 / 14.08 s, 37.7 | 11.84 / 13.69 s, 37.5 | 10.54 / 11.84 s, 46.1 | 10.88 / 12.36 s, 45.8 |
- Results (headless drive 504 flat out, release build, 2026-12-09; the NGP R2 itself 12.56 s, 15.70 s, 40.4 m/s):

  | Car | 0-70 km/h | 0-100 km/h | Peak |
  | --- | --- | --- | --- |
  | AC R2 through the spec, NGP R2 left out (reference Twingo R1) | 12.73 s (+1.4 %) | 15.92 s (+1.4 %) | 39.2 m/s (-3.0 %) |
  | the same on the median path (`--median`, as before) | 12.53 s | 15.67 s | 39.9 m/s |
  | AC Yaris Rally1 through the spec (reference Focus WRC 2006) | 10.94 s | 12.59 s | 44.4 m/s |
  | the same on the median path | 10.91 s | 12.57 s | 44.0 m/s |

  Dependence (`examples/dependence`: the spec onto the full corpus (R2: the NGP R2 left out), onto it minus the seven nearest packs, and onto every third pack; the references differ in all three): R2 Twingo R1 / Golf II GTI / 208 R2, Yaris Focus WRC / Evo IX N4 / GR Yaris Rally2.
  Of the keys in all three packs (R2 all 2534, Yaris 2622: 44 keys of the first are not in the others) **every `spec` and `derived` key is identical** (R2 198 + 258, Yaris 214 + 390) and the 728 (R2) and 569 (Yaris) that differ are `ngp-constant`
  (this took four fixes from the first run: keys computed with a reference value were labelled `derived` before: the tyre sidewall, the hub point, the brake-pressure option maximum, widened option ranges). Drives of the three packs, 0-70 / 0-100 / peak:
  R2 12.73 s / 15.92 s / 39.2, 11.97 s / 15.12 s / 40.1, 12.17 s / 15.34 s / 40.1; Yaris 10.94 s / 12.59 s / 44.4, 12.07 s / 13.92 s / 42.6, 10.85 s / 12.51 s / 44.3. The reference decides the pace by up to 6 % (R2) and 11 % (the Yaris without its seven nearest).
  Editing the spec: the R2's rear spring rate x 1.5, `pack`: only `SpringStiffness` (rear wheels, three surfaces) and `SpringLength` (the free length for the same load) change (test `the_r2_converts_through_the_spec_and_an_edit_changes_only_its_keys`).
  Survey (`examples/survey`, 434 cars, no donor): through the spec 431 convert, the same cars as on the median path and as before: the two Ferraris (no data) and `hk51_traffic_tesla_model3` (one gear); no new failure. Of the 431 the outline was measured for 421 (9 have no car `.kn5`, 1 an unreadable one) and 30 state a displacement.
  Not verified: handling (only the straight-line pace and the diffs' presence), the derived groups' effect on thermal behaviour (NGP's brake and engine temperatures with the new discs and masses), pitch/roll of the spec's inertia against a measurement.

2026-12-10 (the fill and the core fields): the v2 core now states per-axle hardpoints, kind and track
(`axle_geometry`), per-axle tyre width/radius/rim (`tyres`), disc outer radius and mass per axle, the brake torque
total, front share and handbrake torque, the steering ratio, static camber per axle, engine displacement and mass,
and a settable `driveline.rear_torque_split`. Of these only displacement is slot-mapped from NGP packs
(`CylinderVolume_NGP`, a quarter of it, exact); the rest are not read from NGP packs (listed in
`notes/car-model.md`): a fill writes them into the reference pack's text (disc, tyre, engine-mass keys) or reads
them for its derivations (pressures, rack ratio, kept-axle camber, the fit). The per-corner strut terms added for the
physical car's ride height (`corners[w].spring_free_strut_length`, `helper_spring_*`, `bump_stop_length`, `droop_stop_length`,
`bump_stop_rate`, `bump_stop_damping{,_rebound}`) are the exception: slot-mapped from NGP
packs both ways like the springs (see the mapping table in `notes/car-model.md`), so a filled AC car carries its
reference pack's until its own source states them. The core holds `Cd` and `A`; when no
outline measured `A` (10 cars of the survey), the importer states the drag area alone (`aero.drag_area`, the coarser
level of the same description, `Aero::cd_a`) and the fill sets `Cd = CdA / A_peer`, marked Derived. Drives are unchanged by all of
this (below).

Median path vs the single nearest peer (stage 504 flat-out, 12000 steps, baseline captures before the fill;
0-70 / 0-100 s, peak m/s):

| Car | median of seven | single nearest (the fill) |
| --- | --- | --- |
| Celica ST185 gravel | 9.61 / 11.26, 44.2 | 9.67 / 11.37, 44.0 |
| M3 E30 Gr.A | 11.56 / 13.64, 38.5 | 11.10 / 13.13, 40.1 |
| GR Yaris Rally1 | 10.91 / 12.57, 40.6 | 10.94 / 12.59, 40.5 |
| Delta S4 gravel | 9.42 / 10.83, 46.0 | 9.36 / 10.83, 45.6 |
| Escort Mk2 | 11.27 / 13.82, 38.4 | 11.14 / 13.45, 40.0 |

The fill's own drives are bit-identical to the nearest-peer spec drives above (traces compared). Survey through
the fill and the core: 431 of 434, the same three refusals; against the pre-fill specs every car's namespace
differs only by the `CylinderVolume_NGP` hole, and every pre-existing core value is unchanged.

## Open

- Hinge geometry: built and wired ("Suspension geometry"). Open: rears whose pivots are not along the car (the R2's torsion
  beam, the E30) and DWB camber curves a strut cannot follow (NGP only: Physical runs a DWB on its own arms,
  `physical-car.md` "Double wishbone"), live axles, the slow launches above.
- Differentials (AC power/coast/preload against NGP's 11-point maps; an AWD2 centre coupling is a clamped lock, not
  the coupling: AC's torque is `clamp(ramp x (rear - front mean wheel speed), +-max)`, we write `CENTRE_MAX_TORQUE` as
  preload and never read the ramp or `ctrl_awd2.ini`, and no NGP centre type is linear in the speed difference; the
  ramp and max go into the core when the physical car's driveline needs them, user 2026-12-10), turbo keys. Option ranges of
  the dampers and springs (`r_*.lsp` `SpringDamperOptions*`) are the reference pack's: AC's rates can lie outside them.
- Gear counts: 2 to 8 gears (above). Not driven with the stock autopilot beyond row 7.
- Slow launches seen in the survey drives, not gear-related: `ks_abarth_595ss` (RWD, the vintage 32 bhp car, no turbo: the engine collapses from the limiter to ~2700 rpm once first is selected and the car stays under 8 m/s for ~2 s; its `power.lut` peaks at 38 N·m, so the launch is mostly the car's own — 0-70 km/h in 22.3 s on 504 (2026-12-10, spec path), as in the survey), `ysg_golf_r` on stage 504 (was 30.6 s to 70 km/h; on the spec path 9.3 s (2026-12-10), but `add` refuses its protected model outright, so it cannot be imported whole).
- Visuals: built ("Car models"). Open there: lamps lit, damage, needles and displays, wipers, mud; sound (the added car uses its own bank, else the nearest added car's that has one, the template's first; 2026-12-10:
  the Delta S4's own bank is unplayable and its template has none).
- Experimental aero on a converted car: the profile's x0.5 downforce (fitted on NGP's WRC files) also halves an AC car's
  downforce, whose wings are AC's own. Left as is (user, 2026-12-10): `experimental` is a lab tool and the physical
  car reads the core's aero ([physical-car.md](physical-car.md)); a spec car under `--physics experimental` carries
  half its AC downforce. The converter writes the AC force whole. Measured on the spec path (2026-12-10): halving changes
  neither top speed (limiter-bound: GR Yaris 55.2 m/s either way on 568, `--aero wings` against the default) nor a
  150 km/h stop (151 m either way); the force itself halves (Yaris 648 N to 324 N at 150 km/h).

## Car models (`model.rs`, `rbr-ac-cars model CAR --template NGP.sgc --out DIR [--skin NAME] [--name NAME]`)

Writes `Cars/<name>/` (`.sgc`, `.ini`, `_shaders.ini`, textures) that `viewer --car-pack <pack> --car-model <.sgc>` draws.
Uses the model writer in `rbr-car-model` (`Piece`, `Face`, `Style`, `split`, `sgc_file`, `ini_file`, `shaders_file`, `Template`; no
DiRT dependency, `rbr-dirt-rally` uses it too) and `rbr_ac_tracks::assetto::kn5`. The template keeps its
hulls, helpers, cameras, crew and settings. Not done: lamps lit, damage, needles and displays, wipers, mud, wheel sharing.
  Tests: `find_wheels` over synthetic boxes (`model.rs`), `protection.rs` over grids, and with `AC_ROOT` the eight cars that failed or were wrong before convert with wheels at the data's track and wheelbase, and the Alpine is refused as protected.

- KN5: `<car>.kn5` is the best LOD, the largest `.kn5` that is not `collider`, `codriver` or `_lod_*` (Yaris: `toyota_yaris.kn5`
  93 MB beside `_lod_b/c/d`, 2.6/1.2/0.4 MB; R2: one 191 MB file). Every mesh has `lod_in = lod_out = 0` in both, so LODs are separate files.
- Frame = the data's: x left, y up, z forward, right handed (R2 `tire_lf` x +0.75, engine z +1 to +2, `STEER_HR` x +0.15 to
  +0.48 in a left-hand-drive car). To the model: `z` mirrored, normals' z negated, triangle order flipped where the mesh
  winds counter-clockwise about its normals (decided per mesh from the normals).
- Parts by mesh name: dropped are helpers, the glass copies (`Glass_INT`), the instruments' cards, needles and LEDs, the crew's
  models (`copiloto_*`), `LIGHT_*` cards, shadows, the undersides of panels (`hood_int`). The cabin is below. Wheels (`find_wheels`, by place and size, not by name: the cars name them `tire_lf`, `TYRE_LF_MESH`, `x0_tyre_fl_SUB0`, `wheel_lf`, `WHEEL_RR_004`, `GEO_TYRE_LF_27_002`): a tyre is a mesh whose box is 0.85 to 1.25 times the data's tyre diameter high and deep, narrower than 0.8 of it, with `|x|` over a quarter of the track (the spare in the boot is out); left or right by `x`, front or rear by `z` against the middle of the candidates; a corner's tyre is its tallest candidate and the ones as tall within 0.4 radius of it (a tyre of `_SUB0` and `_SUB1`), the hub the centre of their box. Names only exclude `blur`, `dirt`, `shadow`. With each of the four, every other mesh whose box
  centre lies within 0.75 radius of the tyre's centre (rim, disc, bolts; not `caliper`, `pad`, `suspension`) turns with it: node at the hub, vertices about it
  (R2: 3 meshes a wheel, Yaris `OZ_*`, `Tire_*`). Meshes with no extent (the alternative wheel sets a car hides by scaling their node to nothing: 206 WRC, 3274-triangle
  points) and `blur` meshes (motion-blur discs, drawn at speed only) are dropped. Windows: blended meshes named `window`/`glass` that are not lamp lenses,
  by place into `e_window_{f,b,lf,lb,rf,rb}`. The rest, lamp lenses and calipers included, is `e_body` (split at 60000).
- Fit: the KN5's wheel centres' mean on the pack's (rear axle z 0, front `-wheelbase`, hub y `ground_z + tyre radius` with
  `Params::ground_z` -0.12, x +-track/2 from the data): the wheels sit on the physics' rest hubs, the body between them. Mesh
  against data wheelbase: R2 2.491 / 2.490 m, Yaris 2.568 / 2.630 m (the body is 3 cm short at each axle). Template hubs
  (Fiesta R2 2019) are 2.518 m apart at y 0.206: not used for the fit, only reported.
- Materials (`styles()`, `material.rs`, `baked()`): a texture key = diffuse file, normal map, shader class; the AC materials that share a
  key are written into its one texture, each over the texels its triangles cover in the first UVs (`owners_of`, three texels of
  dilation), as that material's tint and specular alpha. Classes: `CarGlass` (opacity = the texture's alpha, 90/255 where it has none) for
  every blended or alpha-tested material, `CarTire` for `ksTyres` (alpha 255, as is), `CarPaint` where the skin overrides the diffuse,
  else `CarTextureNoDirt`. `txNormal` (not `flat*`) is written as is (DirectX green); a material with a gloss and no normal map binds
  `acflat_nm.dds` (4 x 4, 128 128 255), since the renderer reads the diffuse alpha as the specular only with a normal map (`gloss` in
  `shader.wgsl`). Textures longer than 2048 are halved (1024 for an occlusion atlas), BC7 with mips. The skin is `skins/<first by name>/`
  (or `--skin`): its files, `txMaps` ones too, replace the KN5's of the same name.
- AC constants to the renderer's keys. Sources: AC's shaders as AcTools' `Kn5Render` and the Custom Shaders Patch SDK describe them
  (`ksPerPixelMultiMap`'s `txMaps` R = specular, G = exponent factor, B = reflection; overtake.gg "paint work glossiness", assettocorsamods.net "How to use
  txDetail with ksPerPixelMultiMap", the AC Modding Manual): not Kunos documents, and the survey is the evidence for what the cars hold
  (R2, Yaris, Alpine A110, Fiesta WRC, Sport Quattro S1, Xsara: 305 materials, `ksEmissive` 0 in all of them, the scalar read only).

  | AC | Renderer | Evidence / choice |
  | --- | --- | --- |
  | `ksAmbient`, `ksDiffuse` | tint of the texel bytes, `(A + D) / 0.9` capped at 1 (`brightness`), not on paint, glass, tyres | AC lights in gamma space: `texel * (ksAmbient * ambient + ksDiffuse * sun)`; most materials carry 0.4/0.5 (= 1); the Yaris cabin 0.1/0.08 (0.2), Alpine interior 0.12/0.12. Replaces the half-stop `ksDiffuse` tint (a guess) |
  | `txDetail` of a material whose diffuse is an occlusion map (`*_ao.dds`, or `txMaps` = the diffuse) | tint colour: the detail's mean RGB (when `useDetail` is not 0) | Yaris `INT_*`/`EXT_*`: the AO map is white-grey, the colour is the tile (`red.dds`, `chrome.dds` 233, `black_bracket.dds` 37, `alcnt_seats.dds`). Not for real-colour diffuses (the R2's `leather2.dds` grain is skipped) |
  | `ksSpecular`, `ksSpecularEXP`, `txMaps` G | `FinishPhong` = power (`ksSpecularEXP` times the map's mean G, 1 for an occlusion map; 1 to 400), scale (`ksSpecular` cabin, 2.5 outside) | the Phong lobe `pow(r.l, power)`; a map's mean G (0.87 on the Yaris' `ext_map`) |
  | `fresnelC`, `fresnelMaxLevel`, `fresnelEXP` | `FinishFresnel` = min, max, power; `FinishEnvironment` `1 1 1 w`, `w` 1 (soft cube) below exponent 60 | AC's `fresnelC + (max - C) * (1 - n.v)^EXP` is the renderer's `lerp(min, max, (1 - n.v)^power)` for the interior; the exterior takes the same. A mirror outside needs `max` or `C` of 0.25, in the cabin 0.01; below it outside only the sun's highlight (`ksSpecular` of 0.05 up, kind `exterior` with no environment), else no finish |
  | `txMaps` B (reflection) | baked alpha of a mirroring finish; the paint's clear coat strength `B * (0.5 + fresnelMaxLevel)` | the finish's strength is `sat(alpha * FinishSpecular) * fresnel`; paint takes no finish, its coat is `alpha` times the physical reflectance (`shader.wgsl` `coat`). R2 skin map 8 x 8 constant 10 255 74 (B 0.29), Yaris `body_map` B mean 0.35 |
  | `txMaps` R (specular) | baked alpha of a highlight-only finish, times `min(ksSpecular, 1)` | `car_matt.fx` kind: `raw = gloss * gain` |
  | `ksSpecular` 0 and no Fresnel | no finish (alpha 255) | |
  | cabin parts (`Interior`, `Steering`) | kind `plain` (the cabin's light), others `exterior` | the outside copy `e_internal` has no cabin light, as DiRT's |
  | `ksEmissive`, `GlassGL`, `txDetail` normals (`NMDetail`), `txMask`, `txDirt`, `dirt`/`damage` | not read | `ksEmissive` is 0 in the survey; the renderer lights lamps by its own rules |

  Seen (2026-12-09, Wythop, `/tmp/acmat/s`): the Yaris' bumper, splitter, lamp housings and fog lamp now mirror (chrome `0.5/0.8/3`), the
  cabin is black with the coloured buttons, handles and pedals of their tile colours and a sheen on the dash, the paint nearly as
  before; the R2's rims, light bar and lamp trim change a little, its dash is the texture's (mean 18 of 255) as before. Yaris textures
  101 to 49 MB (the AO atlases at 1024 and one texture per atlas instead of one per tint). Not matched to AC's previews (a CSP showroom
  render, not the game's own light): the glass reflects more (windscreen mean 34 to 52 of 255 against 8), the paint's clear coat is
  uncalibrated (alpha scale `PAINT_BASE`, the highlight scale `HIGHLIGHT_SCALE` are by eye), and a material with a map in a different
  UV layout than its diffuse (`txMaps` is sampled by the same normalised UV) is wrong.
- Protected models (`protection.rs`, 2026-12-09, the cause of the "shards"): the KN5s of the Alpine A110 Rally RGT, Clio Rally3, Puma Rally1, 22B, Impreza WRC S12, Evo IV Bandit and two
  Porsches hold per vertex a random sign on each normal component and `x` or `1 - x` on each UV coordinate (positions, indices and tangents are plain): the author's protection against use outside
  Assetto Corsa, which this conversion does not undo (as the track import's rule for protected KN5s). Evidence: half the triangles wind with and half against their
  vertex normals (an ordinary car's 100/0), the UV histogram is symmetric about 0.5, the UV/position edge ratio of the Alpine body is 16.8 per m (a car's 0.1 to 0.4). The renderer's
  per-pixel frame and lighting then change at every triangle. Detector: a file is protected when over 30% of its triangles are in meshes that wind both ways (at least 20 triangles and a fifth of the
  clearly-wound ones each way); the protected cars' are 90% and up, an ordinary car's double-sided parts under 5%. `model` (so `add` and the launcher's Import) stops with "the author
  protected this model against use outside Assetto Corsa" and writes nothing.
- Checked per car 2026-12-09 (`model` with the added Fiesta R2 2019 as template, one outside shot of each at Wythop, the viewer's fly-by at frame 2500, on a throwaway physics pack from `convert`;
  66 cars of the install whose `ui_car.json` mentions rally, 33 of them rally cars by class or tags). Wheels: the tracks of the mesh against the data differ by up to 11 cm (911 RSR 11, Delta S4 9, AMG GT3 9, Polo WRC 6 to 8, Escort Mk2 7, Fiesta WRC 4 to 8; R2, Sierra, 206, Fabia within 2 cm), the wheelbase by up to 6 cm (Yaris, 2.568 against 2.630 m): the meshes, not the finder (`Report::fit`).

  | Cars | State | What is wrong |
  | --- | --- | --- |
  | 42: Fabia WRC 2005, 206 WRC, Xsara, Sport Quattro (rally, S1 E2), Escort Mk2 (and its night copy), Polo WRC 2015, Delta S4 (three), Yaris WRC, Fiesta WRC (two), DS3 WRC 2015, Focus WRC 2001, Celica ST185 (two) and ST205, M3 E30 Gr.A rally, Sierra RS500, Fiesta R2 and Rally3, Corolla GR, 106 Rallye (two), A1 S1, Quattro, Lotus 25 and 98T, Miura, 190 Evo2, AMG GT3, 911 RSR, GT3 Cup, 911 R, GT86, X-Bow, 348, F50, S2000, Viper, LFA | good | Seen, no black, shards, inside-out faces or missing textures; wheels in the arches. Not checked: lamps, damage, cockpit (as before). |
  | Alpine A110 Rally RGT, Clio Rally3, Puma Rally1, Evo IV Bandit, Impreza WRC S12, 22B, 911 GT3 RS tuned (cky), 992 GT3 RS (cky), 911 GT3 RS performance (sl) | protected | refused (above) |
  | Fiesta Rally2 (Ford_Fiesta_Rally2), M3 GT2 V12 Swap | pack fixed 2026-12-09 | `data.acd` decrypts under the lower-cased folder name |
  | AE86 (four), Escort Mk1 | pack fixed 2026-12-09 | live axle `AXLE`: the baseline's rear geometry |
  | Evo 6 TME | pack fixed 2026-12-09 | `STEER_LOCK=396 (2.2)`: the comment broke the read |
  | M3 E36 stock euro | error | no car `.kn5` |
  | 488 Pista, SF70H, Aventador SV, P1 GTR, 911 GT3 RS, 918, Escort Mk2 night | model good, pack now converts (7 and 8 gears, 2026-12-09) | the night copy: a shell quoting slip in the sweep |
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

## Adding to the launcher (`add.rs`, `rbr-ac-cars add CAR [--skin NAME] [--cars DIR] [--vehicles DIR]`, `list-addable [AC_ROOT]`)

`add` makes an AC car a spec car of its own in the player's spec cars folder (`<player folder>/vehicles/<id>/`,
`rbr_btb::player::VEHICLES`; `--vehicles` picks another, `--cars` the added cars folder the template is read from,
`CAR` a folder or a name under `$AC_ROOT/content/cars`). The id is `ac-` and the AC folder's name lowercased (refused
characters as spaces, as the display name). Staged in the hidden sibling `.<id>.new`, renamed into place only when
every step succeeded; nothing is written on an error or a cancel. Written there:
- `car.json`: the v2 core filled from the single nearest peer (`rbr_ngp_car::fill_ngp`; peers = RSF's packs and the
  added cars' own, old AC and DiRT imports left out), its `ngp` namespace included. `name` is the display name
  (`ui/ui_car.json`'s, else the folder's), `year` from `ui_car.json`, `group` when its `class` or a tag names one outright (`grA`, `R2`, `Rally1`, `WRC`; none otherwise, not the template's: user 2026-12-10). A car without peers fails before
  anything is written.
- `Cars/AC_<folder>/`: `model::convert` on the template, written under the staging folder (`<out>/Cars/<name>/`).
  Template rule: of the added cars (`cars.ini`, ours `AC_*` and `DiRT_*` excluded) whose model has `<name>.sgc`,
  `.ini` and `_settings.ini` (exact case: a download with `5GTT_settings.ini` beside `5gtt.sgc` fails the writer on a
  case-sensitive file system), the one with the AC car's drive layout (`FWD`, `RWD`, `4WD`/`AWD`) and the nearest
  wheelbase (left and rear left wheel centres of the `.sgc`), then the first by name; any layout if none has it. The
  template supplies hulls, cameras, crew and, when the car has no playable bank of its own, its bank (below).
- `AudioFMOD/<bank>.bank` with its `.strings.bank`: the car's own (below), else the template's bank copied in.

Adding again replaces the folder. The launcher lists the folder as a spec car (`catalog::spec_car`: its `car.json`,
one model, one bank) and its removal (`catalog::remove_spec`) drops the folder. No pack, `cars.ini` section or
model is written in the added cars any more; the template is only read there.

Old pack-format imports (`rsfdata/cars/<name> (Assetto Corsa)/` and their section) are left alone: the launcher
still lists and removes them as pack cars, and the suffix still tells them as AC imports. When the same AC car is
added again as a spec car, the launcher caller removes the old entry after the new folder is in, through
`car_packs::remove` (section, pack folder, model and bank), so it is not listed twice; a cancel or failure removes
nothing. New spec imports are told as AC imports by their `ac-` folder (`car_browser::is_ac_import`), in the Cars
page source line alongside their spec folder.

- Launcher Import (`crates/rbr-launcher/src/content/kind/ac_car.rs`, one row in `KINDS` after the track kind): a folder
  or archive (zip, 7z, rar) holding a folder with a `.kn5` and `data.acd` or `data/car.ini` and not a track's
  `data/surfaces.ini` (`car_dirs`; each car of a pack is offered, the outermost folder wins). Unpacked into a hidden
  folder in `cars/`: only `data.acd`, `data/`, the model `kn5_path` picks, the first skin, `ui/ui_car.json`,
  `sfx/*.bank`; the folders are lower-cased as the converter reads them. Then `add::add_stoppable` on a thread with
  Cancel (checked between steps and textures: the staged folder is removed). The peers are the listed packs' folders
  (`Known::packs`) and the added cars'. Adding again replaces the spec folder (no "already added" refusal). Failures
  show in Last import as "can't be converted: <why>". Get more cars links AC Rally Central's cars page (a link, no
  download). Checked with `AC_ROOT=… RBR_RSF=… cargo test -p rbr-launcher a_real_car -- --nocapture` (R2 zipped,
  added as `vehicles/ac-r2_ford_fiesta_2020/`, cancel clean, re-add replaces, listed through `spec_car`).
- Sound: the car's `sfx/<folder>.bank` (any case) is copied to the folder's `AudioFMOD/AC_<folder>.bank` with its
  `GUIDs.txt` as `AC_<folder>.strings.bank` beside it. Only when `Bank::playable` (an engine event with recordings,
  every recording in PCM or a Vorbis setup the player has); else the template's bank (its `bank` in `cars.ini`,
  resolved as the launcher resolves it) is copied in with its `.strings.bank`, and a note says why. How the player
  reads AC banks: `notes/sound.md` "Assetto Corsa banks". The R2 and the Yaris WRC play; 206 of the 252 AC cars with
  a bank do (`rbr-formats` test `every_ac_bank_reads`).
- Skins: the first (or `--skin`) only; the launcher's Skin box lists the model's own `skins/`, which `model::convert`
  does not write.
