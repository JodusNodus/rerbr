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

## Runs (headless autopilot, `--rsf-stage 504 --flat-out`, release build of main, 2026-12-09)

| Car | 0-70 km/h | 0-100 km/h | Peak |
| --- | --- | --- | --- |
| NGP Fiesta R2 (donor) | 12.56 s | 15.70 s | 40.4 m/s |
| AC R2 Fiesta 2020 on that donor | 12.14 s | 15.36 s | 40.0 m/s |
| NGP Focus WRC 2006 (donor) | 9.51 s | 11.42 s | 45.4 m/s |
| AC Yaris WRC on that donor | 11.08 s | 12.75 s | 45.4 m/s |

(Times include the start wait; the path, not the car, limits the peak.) The R2 pair is the same real car, so it checks
the pipeline, not the geometry: the hinge geometry is the donor's. No oracle exists for the Yaris.

## Open

- Hinge geometry from AC's points. NGP: lower wishbone hinge (`vecJointMount`/`vecJointAxis`/`WishboneLength`), steering
  and strut points in a vehicle frame (origin at the rear axle, y negative forward) and a strut frame. AC: points
  relative to the wheel centre. Signs and the strut frame are unchecked; compare camber and toe against travel for the
  two R2s before writing it. A DWB rear (the R2 mod's has identical top and bottom points) needs an equivalent strut.
- Differentials (AC power/coast/preload against NGP's 11-point maps), brakes (torque against pressure and piston area),
  roll bars (different units), downforce (`CL`), turbo keys.
- The donor is chosen by hand (`--donor`).
- Visuals: a KN5 car loader; the cars are 1 to 1.5 GB with four LODs and PBR materials.
