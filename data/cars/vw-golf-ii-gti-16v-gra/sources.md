# VW Golf II GTI 16V Group A: sources and grades

Built only from public sources held in the reference library (`~/rerbr-dev/references/vehicle/sources/`, not in git); source folders are named by slug. No other game's, NGP's or simulator's values were used. Grades: **M** official document or measurement; **D** derived by a stated rule or taken from a secondary digest of official data (evidence column says which); **G** guess with the reasoning. Evidence class: official (homologation form, FIA regulation), secondary (a digest or data site of a road car), weak (a forum post, a dealer page, another car's measurement), none.

Counts of table rows (a row can cover several values): M 11, D 17, G 19.

The car is in a ground-origin frame (x forward from the rear axle, y left, z up, z = 0 the ground with the car at static ride); `cg` and the hubs are at the static ride, the init pose hangs lower by the stop-gap rule below. The spec's `provenance` map holds the same grades coarsely (`published`, `derived`, `guess`).

| Field | Value | Unit | Source (folder, page / item) | Grade | Evidence | Note |
|---|---|---|---|---|---|---|
| wheelbase | 2.475 | m | fia-1986-homologation-a5295-golf-gti-16v p.2 item 206 | M | official |  |
| mass | 960.0 | kg | techracingcars-vw-golf-mk2-gti-16v-group-a (920-960 kg), ihle-motorsport-vw-golf-gti-16v-group-a (960 kg = Gr A minimum) | D | secondary | empty car, no crew, no fuel margin; Appendix J 1987 Art.255 gives 880 kg for 1.6-2.0 L (this step is lower; the later 960 kg scale is the one cited by the dealer) |
| cg[0] | 1.5345 | m from rear axle | techracingcars-vw-golf-mk2-gti-16v-group-a 62/38 front/rear; autodata-vw-golf-ii-gti-16v-139hp/carfolio 63 % front | D | secondary | x = 0.62 * wheelbase |
| cg[1] | 0.0 | m | centre plane | D | none | symmetric |
| cg[2] | 0.47 | m above ground at static | typical hatch CG 0.375-0.39 x roof height 1.405 = 0.53 (evidence note "CG height and inertia"); lowered rally car 0.47 | G | none | lowered and stripped, cage adds above: guess |
| inertia | [290.5, 1176.6, 1275.9] | kg m2 | box formula k m (a2+b2)/12 with k_xx .757 k_yy .823 k_zz .852 (previati-mastinu-gobbi-2024-inertia, notes/vehicle-dynamics-evidence.md), L 3.987 W 1.680 H 1.405 (techracingcars-vw-golf-mk2-gti-16v-group-a) | D | secondary | box formula on public dimensions |
| tyre_radius | 0.2975 | m | techracingcars-vw-golf-mk2-gti-16v-group-a: tarmac tyre 210/595-15 (width/diameter 595 mm) | D | secondary | D/2 |
| engine.torque | [[1100, 118], [2000, 128], [3000, 152], [4000, 184], [4800, 200], [6000, 200], [7200, 192], [8000, 172]] | rpm, N m | techracingcars-vw-golf-mk2-gti-16v-group-a: 195 HP at 7200 rpm and 200 N m at 4800 rpm (these two points); other knots a guessed shape (flat to the power peak, road KR 168 N m at 4600 and 139 PS at 6100 as the lower bound, autodata-vw-golf-ii-gti-16v-139hp) | G | secondary | two published points, the rest a guess |
| engine.idle_rpm | 1100.0 | rpm | guess: race 16V idle | G | none |  |
| engine.rev_limit_rpm | 8000.0 | rpm | ihle-motorsport-vw-golf-gti-16v-group-a power peak 7900 rpm; limit a guess above the peak | G | weak |  |
| engine.displacement | 0.001781 | m3 | fia-1986-homologation-a5295-golf-gti-16v item 307 (1781 cm3) | M | official |  |
| engine.inertia | 0.1 | kg m2 | flywheel min 5.05 kg (fia-1986-homologation-a5295-golf-gti-16v item 320b, OCR) as a disc r 0.095 m = 0.023, crank and clutch guess; road 1.4 L crank+flywheel 0.131 (notes/vehicle-dynamics-evidence.md, "Engine rotating inertia") | G | weak |  |
| engine.turbo | false | - | fia-1986-homologation-a5295-golf-gti-16v item 304 (no supercharging) | M | official |  |
| driveline.layout | fwd | - | fia-1986-homologation-a5295-golf-gti-16v item 301 | M | official |  |
| driveline.gear_ratios (tarmac, gravel) | [2.727, 2.063, 1.684, 1.429, 1.261] | - | fia-1986-homologation-a5295-golf-gti-16v item 603e additional gearbox (30:11, 33:16, 32:19, 30:21, 29:23); techracingcars-vw-golf-mk2-gti-16v-group-a; choice of this set for rally a guess (the road set 3.455/2.118/1.444/1.129/0.912 gives 268 km/h at the limiter) | M | official | values official, choice a guess |
| driveline.reverse_ratio | 3.167 | - | fia-1986-homologation-a5295-golf-gti-16v item 603e (38:12) | M | official |  |
| driveline.final_drive tarmac | 3.667 | - | fia-1986-homologation-a5295-golf-gti-16v item 605b (66:18) | M | official |  |
| driveline.final_drive gravel | 4.2 | - | techracingcars-vw-golf-mk2-gti-16v-group-a final drive list (63:15) of the homologated options; choice a guess | M | secondary | value from the form via a digest |
| driveline.efficiency | 0.92 | - | manual gearbox + CV joints 0.925-0.975 gearbox only (patel-2012-manual-transmission-power-losses, evidence note); less joints and a straight-cut-like race box | G | weak |  |
| driveline.gearbox_kind | h_pattern | - | H gate (form 603f) | M | official |  |
| driveline.diffs.front | torque_biasing preload 10, power 0.43, coast 0.25 | N m, - | techracingcars-vw-golf-mk2-gti-16v-group-a: helical-gear limited-slip front differential (the form's item 605d is blank in the OCR); bias ratio 2.5:1 power (0.43), 1.7:1 coast a guess | G | secondary | kind from a digest, values guesses |
| aero.drag_coefficient | 0.34 | - | autodata-vw-golf-ii-gti-16v-139hp: Cd 0.34 (road car) | D | secondary | road figure; rally body (lamps, no skirt, higher) not corrected |
| aero.frontal_area | 1.95 | m2 | 0.84-0.85 x width 1.665 x height 1.405 (typical product rule); width and height from autodata-vw-golf-ii-gti-16v-139hp | G | none |  |
| steering.steering_wheel_lock_rad | 10.2102 | rad | techracingcars-vw-golf-mk2-gti-16v-group-a: 3.25 turns lock to lock (1.625 each way) | D | secondary |  |
| steering.ratio | 20.8 | - | fia-1986-homologation-a5295-golf-gti-16v item 804b (20.8:1; transcription note in source.md); 16.8 and 15:1 options in extensions | M | official |  |
| steering.road_wheel_lock_rad | 0.6 | rad | turning circle 10.5 m (autodata-vw-golf-ii-gti-16v-139hp) with wheelbase 2.475, track 1.427 gives outer ~29 deg, inner ~40 deg (mean 0.60 rad); sw lock / ratio = 0.49 rad mean; picked 0.60 as the inner angle, evidence range 33-37 deg (evidence note, STEERING_ARM) | G | weak | the two bounds disagree: 0.49 rad (ratio) vs 0.60-0.69 (turning circle) |
| steering.rack_travel_per_turn | 0.039 | m | 2 pi x steering arm 0.13 m / ratio 20.8 (arm 0.13-0.15 m on real racks, evidence note STEERING_ARM) | G | weak |  |
| brakes.total_torque | 5257.0 | N m | 2 mu P A r per wheel: mu 0.5 (pad, evidence note), P front 70 bar rear 50 bar (no servo in Group A, form ext 2 "without servo"; guess), front 4-piston bore 41.3 mm, 280 mm vented disc, rear 2-piston 41.3 mm on 240 mm (fia-1986-homologation-a5295-golf-gti-16v ext 5/2ER, techracingcars-vw-golf-mk2-gti-16v-group-a); r_eff = disc radius less 32/30 mm (guess) | D | secondary | calipers and discs from homologation extensions, pressure and mu guesses |
| brakes.front_share | 0.771 | - | from the same sizing | D | secondary |  |
| brakes.disc_radius | [0.14, 0.12] | m [front, rear] | techracingcars-vw-golf-mk2-gti-16v-group-a: Lockheed/Girling front 280 mm vented, rear 240 mm (homologated sizes) | M | official |  |
| brakes.disc_mass | [5.0, 2.2] | kg [front, rear] | vented 280 x 24 mm cast iron guess; solid 240 x 10 mm guess | G | none |  |
| tyres.*.width/radius tarmac | [0.21, 0.2975] | m | techracingcars-vw-golf-mk2-gti-16v-group-a: Pirelli SG90 tarmac 210/595-15 (width mm / diameter mm); rim 15 in | D | secondary | read as width/diameter; the form itself lists 14 in rims (item 801: 355.6 mm) for the base car |
| tyres.*.width/radius gravel | [0.155, 0.33] | m | techracingcars-vw-golf-mk2-gti-16v-group-a: gravel 155/90-15, read as width 155 mm, aspect 90 %: D = 381 + 2 x 0.9 x 155 = 660 mm | D | weak | marking unusual; a guess of the reading |
| tyres.*.spin_inertia tarmac/gravel | [0.98, 1.21] | kg m2 | 0.6 (tyre 9.5/10 kg + rim 7 kg) R^2 + 0.1 (disc, hub) (evidence note "WHEEL_ROTATING_MASS_SHARE" rule; masses guessed) | D | weak |  |
| tyres.*.vertical_stiffness tarmac/gravel | [250000.0, 190000.0] | N/m | racing slick 221-251 N/mm at 1.2-1.5 bar; road tyre 163-262 (evidence note, tyre vertical stiffness row) | D | weak |  |
| suspension.[front].motion_ratio_at_init | 1.08 | - | spring travel ~0.93 of wheel travel on a MacPherson strut tilted ~10 deg (evidence note: strut MR 0.95 assumed) | G | weak |  |
| suspension.[rear].motion_ratio_at_init | 1.18 | - | spring/damper strut on a trailing arm, element travel ~0.85 of the wheel | G | none |  |
| corners.*.unsprung_mass | [40.0, 35.0] | kg [front, rear] | BMW 318i MacPherson corner 40.7/41.5 kg identified on a damper rig, Astra II rear 35 kg (beissbarth-1999-in-situ-shock-absorber-test-patent, evidence note UNSPRUNG_MASS row) | D | weak | other cars |
| corners.*.spring_rate tarmac [F,R] | [90000.0, 70000.0] | N/m at the spring (element) | rallye-magazin-forum-golf-2-gti-16v-technik: a maker's rough guideline for a Golf II 16V on coilovers, asphalt 90/70 N/mm (weak: forum; spring vs wheel rate not stated, read as the spring) | D | weak |  |
| corners.*.spring_rate gravel [F,R] | [60000.0, 40000.0] | N/m at the spring | rallye-magazin-forum-golf-2-gti-16v-technik: gravel 60/40 N/mm (same post) | D | weak |  |
| corners.*.bump/rebound_damping | zeta 0.8 bump, 1.1 rebound of critical at the wheel rate, sprung corner mass; tarmac F 8320/11440 R 6065/8339; gravel F 6793/9341 R 4584/6304 N s/m at the element | N s/m | secants of a rally damper (kth-2011-wrc-damper-model-ohlins-tpx, evidence note: zeta about 0.8/1.1) | G | weak | no Golf damper data found; Bilstein B16 named only in the forum thread |
| corners.*.bump/droop stop gaps from static (wheel) | tarmac 50/55 mm bump, 60/65 mm droop; gravel 80/85, 100/110 mm [F/R] | m | guess; Group A tarmac lowered, gravel travel longer (Evo V Group A tarmac 160 mm total, evidence note stop-lengths row, tech-racingcars wiki) | G | weak |  |
| corners.*.bump_stop_rate | 80000.0 | N/m | evidence note FALLBACK_BUMP_STOP_RATE (low confidence) | G | weak |  |
| corners.*.spring_free_strut_length / platform_height / stop lengths datum | computed so the static load sits at the stated stop gaps; datum bump_stop_length 0.30 m | m | derived: spring free = static length + sprung corner load x MR / spring rate | D | none | the 0.30 m datum is arbitrary, only differences enter |
| axles.front.anti_roll_bar tarmac/gravel | [17183.863707681812, 6873.545483072725] | N/m element diff | roll stiffness K_phi front 30 (gravel 12) kN m/rad as (K_phi / track^2) x MR^2; front bar 15-30 mm (techracingcars-vw-golf-mk2-gti-16v-group-a); Rally4 bars 8-47 kN m/rad (evidence note) | G | weak |  |
| axles.rear.anti_roll_bar | absent | | the rear has no separate bar in the spec: the beam's twist (below) is the rear's roll element on both surfaces (the group's form lists an adjustable bar; no rate found) | G | none |  |
| axle_geometry.rear.kind | twist_beam | | `fia-1986-homologation-a5295-golf-gti-16v` and techracingcars: "torsion beam axle with trailing arm, coil springs, telescopic gas shock absorbers" | M | official |  |
| axle_geometry.rear.beam_torsional_stiffness | 20000.0 | N m/rad | the earlier rear roll guess (K_phi rear 20 kN m/rad, now carried by the beam); beams alone measure 30.6 kN m/rad on a Rally4 (peugeot-sport-2021-208-rally4-user-guide via the evidence note, anti-roll bar row), a road Golf's is softer | G | weak | gravel's earlier 8 kN m/rad guess is gone: a beam does not change with the surface |
| axle_geometry.rear.beam_shear_centre | [0.10, 0.0, 0.22] | m, ground-origin frame | beam 0.10 m ahead of the wheel centres, shear centre 45 mm below their height (0.2646 m): an open V section's shear centre lies below its centroid (Heissing and Ersoy, Chassis Handbook; Milliken, RCVD ch. 19); the figures are a guess and set the roll steer (0.26 deg of axle yaw for 60 mm of travel difference) | G | none |  |
| suspension.[rear].lower_arm_pivot / lower_arm_axis | [0.42, +-0.37, 0.27] / [0, 1, 0] | m | trailing-arm bushes 0.42 m ahead of the wheel centre, 0.37 m off the centre line, 5 mm above the hub; the bush axes' plan-view angle is not modelled (the arms turn about the line through the two bushes) | G | none |  |
| axles.*.static_camber_deg | [-1.0, -1.0] | deg | guess (tarmac); gravel -0.5 | G | none |  |

## Sources used (library folders under `~/rerbr-dev/references/vehicle/sources/`)

- `fia-1986-homologation-a5295-golf-gti-16v` (official; base form and 19 extensions in one 67-page scan, OCR partly garbled): wheelbase, displacement, gear sets, final drive 66:18, steering ratio 20.8:1, rim 355.6 mm, base brakes, brake options, strut and rear beam kinds. The form lists no weight, power or track.
- `fia-1987-appendix-j-yearbook` (official): Art. 255 minimum weight 880 kg for 1.6-2.0 L. The spec uses 960 kg (see below).
- `techracingcars-vw-golf-mk2-gti-16v-group-a` (secondary digest of the form plus unreferenced figures): tracks, weight and distribution, Group A power and torque points, steering turns, tyres, diff kind, front ARB range.
- `autodata-vw-golf-ii-gti-16v-139hp` (secondary, road car): Cd 0.34, dimensions, turning circle, road power and torque.
- `ihle-motorsport-vw-golf-gti-16v-group-a`, `rallye-magazin-forum-golf-2-gti-16v-technik` (weak): a dealer's Group A car, a forum post quoting a maker's spring guideline.
- `fia-1987-homologation-a5327-bmw-m3-e30` (stored for later, scan without text layer), `commonroad-vehicle-models-3-0-2-parameters` (BSD; Ford Escort, BMW 320i, VW Vanagon DOT-based sets; the BMW 320i's generation is not stated, its 4.508 m length is not an E30's; not used for any Golf value).
- Rules for guessed numbers come from `notes/vehicle-dynamics-evidence.md` and the sources it lists.

## What the physical car makes of this spec

- Front: a strut, but the core gives no hardpoints (no source found: no lower-arm pivot, top mount, rack end), so `build.rs` falls to its straight kinematic table (hub, spin axis and motion ratio at init, steering arm from rack travel over the lock); the front strut's camber gain, caster and scrub are not modelled for this car.
- Rear: a twist-beam axle (`SuspensionKind::TwistBeam`, `Kinematics::twist_beam`, `notes/physical-car.md` "Twist-beam axle"): each trailing arm turns about the line through the two bushes (the wheel centre on an arc, the spin axis turning with it), parallel bump twists nothing, roll twists the beam by the travel difference: its torsional stiffness is a bar at the wheels (`K_t / track^2 x MR^2`) and the shear-centre line's place against the wheel centres yaws the axle (roll steer).

## Spec fields missing (not added)

- The twist beam's bush angles in plan and its camber change in single-wheel bump (the arms turn about one axis through the bushes).
- Strut hardpoints as a published-figure mode (caster, KPI, scrub radius as plain numbers when no hardpoints are known): `AxleGeometry` has the fields but `build.rs` does not read them.
- A rack ratio with road-wheel angle for the straight table is derived from `road_wheel_lock_rad`; the two sources disagree (ratio gives 0.49 rad mean, the turning circle 0.6-0.7).
- Per-corner brake `piston_area` semantics (clamp area per pad side vs total): the spec states `brakes.total_torque` and `front_share` instead.
- Brake pad friction and line pressure at spec level are used only through `max_torque()`; no field for the master-cylinder balance bar.
- Crew and fuel mass: `mass` is the empty car; a rally car runs ~160 kg heavier with crew and fuel and the spec has no field for a load case.
- Differential bias ratio (the spec has `lock_power`/`lock_coast` as 0..1 fractions; a helical diff's torque-bias ratio 2.5:1 is entered as 0.43).
- Engine torque as a published curve: the homologation has no curve, only two points.

## Checks run

- `crates/rerbr-car-physics/tests/golf_spec.rs`: the spec reads, resolves for the tarmac and gravel variants with their default setups, builds on the physical car, rests at the stated CG height (0.47 m tarmac; gravel 0.525 m against 0.5295 stated) with the loads summing to the weight, and accelerates (0-100 km/h 5.4 s on the flat plane, curve engine).
- `rbr-standalone --car-tests --ct-spec data/cars/vw-golf-ii-gti-16v-gra/car.json --ct-cars golf --ct-pairing plain --ct-tyre brush-default --ct-noise 0` (pad-tarmac): 20 of 64 metrics within the bar against the installed NGP Golf pack; the pack-built physical Golf passes 46 of 64 on the same run. The comparison of values and results with NGP's pack is kept outside git (reference library `golf-spec-comparison.md`).
- The stage run on RSF 504 could not run: the install on this machine has no stage 504 or 345 under `Maps`.
