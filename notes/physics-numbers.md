# What Physical's numbers rest on

Every number of the physics code with what its comment says it rests on, written by `scripts/physics-docs.py --write`. To
change a row, change the comment. What the numbers lead to stands [beside the real thing](physical-realism.md#against-the-real-thing).

| Rests on | Meaning |
| --- | --- |
| Decision | The owner chose it, with the evidence named beside it |
| Guess | Nothing gives this value. What is named beside it brackets it or is near it. One guess in a comment makes a guess of every number under it |
| Set to match | Chosen so that the model gives a measurement, which no longer tests it |
| Inferred | Derived from other data or from mechanics |
| Source | A measurement, paper, maker or textbook, named beside it: of the thing itself or, more often, of [something like it](physical-realism.md#evidence-kinds) |
| The game's | From NGP or 1.02 |
| Setting | A definition or a setting of the calculation: it claims nothing about a car. Counted, not listed |

Not here: each tyre type's values ([sources](../data/tyres/SOURCES.md)), each car's (its folder in rerbr-cars), and a number written
inside a formula or as a fallback where it is used, which the script does not read.

<!-- outcomes:start -->
| Rests on | Tyres | Car | Engine | Body hits | Damage | Water | Ground | Wheel feel | All |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Decision | 6 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 7 |
| Guess | 21 | 91 | 64 | 9 | 1 | 52 | 1 | 3 | 242 |
| Set to match | 14 | 1 | 2 | 1 | 0 | 0 | 1 | 1 | 20 |
| Inferred | 1 | 3 | 22 | 0 | 0 | 2 | 1 | 0 | 29 |
| Source | 68 | 33 | 23 | 5 | 0 | 2 | 2 | 0 | 133 |
| The game's | 2 | 13 | 2 | 0 | 15 | 0 | 0 | 0 | 32 |
| Setting | 7 | 18 | 13 | 30 | 0 | 11 | 2 | 0 | 81 |

## Tyres

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `BORE_RADIUS_SHARE` | 2.0 / 3.0 | The bore radius over the contact radius | source | Rill, eq. 3.98 | bore.rs |
| `RELAXATION_OVER_HALF_LENGTH` | 5.0 / 6.0 | The twist's relaxation length over the patch's half length at zero slip | source | arXiv 2303.03018; Rill's Fig. 3.47 | bore.rs |
| `PARKING_SPEED` | 0.1 | The rolling speed, m/s, by which van der Jagt's rounding of the slide has faded out | guess |  | bore.rs |
| `M_CY` | 0.6 | Load exponent of the cornering stiffness, Cy ~ Fz^M_CY | source | arXiv 2305.18422; avon-racing-tyre-data-2001-2003 | brush.rs |
| `M_CX` | 1.2 | Load exponent of the longitudinal slip stiffness, Cx ~ Fz^M_CX | source | MF 6.1 | brush.rs |
| `KX_OVER_KY` | 1.4 | Longitudinal over cornering stiffness at the nominal load | source | MF 6.1; github-race-tyre-tir-2026 | brush.rs |
| `HARD_KX_OVER_KY` | 1.1 * KX_OVER_KY | The hard-surface brush's longitudinal over cornering stiffness, 1.1 times `KX_OVER_KY` | set to match |  | brush.rs |
| `N_MU_Y` | 0.87 | Load exponent of the lateral peak force from the reference load up, Fy ~ Fz^N_MU_Y | source | arXiv 2305.18422 | brush.rs |
| `N_MU_X` | 0.93 | Load exponent of the longitudinal peak force | source | MF 6.1 | brush.rs |
| `M_TRAIL` | 0.35 | Load exponent of the pneumatic trail at small slip over the half contact length, t0/a ∝ Fz^M_TRAIL | source | MF 6.1 | brush.rs |
| `M_HALF_LENGTH` | 0.6 | Load exponent of the contact patch's half length, a ∝ Fz^0.6 | source | MF 6.1 | brush.rs |
| `V_S`, `STRIBECK_EXP`, `MU_C_OVER_S`, `SPEED_DECAY` | 7.0; 3.0; 0.8; 0.008 | The friction curve against sliding speed | set to match | Control 4, 1998; VSD 39, 2003; Lambourn & Wesley, TRL PPR496 2010; SAE 760029; TRR 621 | brush.rs |
| `V_SHAPE` | 16.7 | The rolling speed, m/s, above which the friction's sliding speed scales with the theoretical slip instead of … | source | MF 6.1; SAE 760029; TRR 621 | brush.rs |
| `WET_LEAD_LOSS` | 0.4 | The share of the static friction's lead sideways that a fully wet road takes from the start | set to match |  | brush.rs |
| `SLIDE_SLIP_V_MIN` | 2.8 | The lowest speed, m/s, the lateral transition follows the slip at | source | SAE 760029 | brush.rs |
| `FILM_MAX` | 0.7e-3 | Water film at W = 1 | source | PLOS ONE 2025, Table 2; ASTM E274 | brush.rs |
| `TREAD_NEW` | 8.0e-3 | Groove depth of a new tyre, 8 mm | source | ADAC's 2026 | brush.rs |
| `ROAD_TEXTURE` | 0.7e-3 | Mean profile depth of the road's macrotexture, 0.7 mm, which drains with the grooves and keeps a lifted … | source | LCA 2017 | brush.rs |
| `V_TOTAL` | 24.98 | Total hydroplaning speed, m/s | source | NASA TN D-2056 | brush.rs |
| `DRAIN_SPEED` | 6.3 | Drainage speed of the tread, m/s | set to match | Williams & Evans, ASTM STP 793, 1983; SWOV R-73-08, 1973; TRR 621 | brush.rs |
| `FILM_EXP` | 0.43 | The onset's film exponent | source | Ketabdari et al., PLOS ONE 2022 | brush.rs |
| `LIFT_AT` | 2.2 | Speed over v_on at which a patch on a road without texture is wholly lifted, unless `V_TOTAL` is higher | set to match |  | brush.rs |
| `TEXTURE_LIFT` | 50.0 | The road texture's share of the speed of whole lift, m/s, at a texture and film of 0.7 mm, ∝ texture and … | set to match |  | brush.rs |
| `WET_KEPT` | 0.05 | Wet friction kept at total hydroplaning | source | Horne & Dreher, NASA TN D-2056, 1963 | brush.rs |
| `WET_COULOMB_LOSS` | 0.25 | The Coulomb level's loss on a wet surface at fast sliding, times the wetness W | set to match | Lambourn & Wesley, TRL PPR496 2010; ASTM E274 | brush.rs |
| `LOW_MU_KNEE`, `LOW_MU_EXPONENT` | 0.55; 1.0 | Slip stiffness on low-friction hard surfaces | source | Lund 2007, Table 7.1; SAE 2010-01-0374 | brush.rs |
| `CAMBER_OVER_CORNERING` | 0.05 | Camber stiffness over cornering stiffness, C_gamma / C_alpha | source | MF 6.1; MF 5.2; Bruzelius & Jacobson, Meccanica 2021 | brush.rs |
| `CAMBER_MU_LIMIT` | 10.0 * core::f64::consts::PI / 180.0 | The inclination past which the peak friction's camber term stops growing, rad | guess |  | brush.rs |
| `THIN_FILM_LOSS` | 0.0037 | The wet peak's loss with speed on a thin film, per m/s over `THIN_FILM_FROM` at W = 1 | decision | Räder, 1986; Rallye Deutschland 2017; Beautru 2012 | brush.rs |
| `THIN_FILM_FROM` | 60.0 / 3.6 | The speed the thin-film loss starts from, m/s | source | Reimpell & Sponagel 1986 | brush.rs |
| `THIN_FILM_BY_FILM` | [(0.0, 0.0), (0.2, 0.0014), (0.5, 0.0058), (0.7, 0.0074), … | The thin-film loss of Reimpell & Sponagel 1986 per m/s over 60 km/h against the film, mm | source | Reimpell & Sponagel 1986 | brush.rs |
| `WATER_DENSITY` | 1000.0 | Water's density, kg/m^3 | source | textbook: fresh water | brush.rs |
| `DISPLACEMENT_DRAG` | 0.75 | The displacement drag coefficient of a tyre in standing water on its frontal area in the water, below its … | source | EASA NPA 14/2004 | brush.rs |
| `DRAG_FROM` | [0.5e-3, 1.5e-3] | The depths over which standing water starts to drag, m | guess |  | brush.rs |
| `DAMP_W` | 0.25 | The wetness of NGP's damp tarmac, where `DAMP_LOSS` is whole | the game's |  | brush.rs |
| `DAMP_LOSS` | 0.098 | The friction lost at damp on top of NGP's damp surface values, so that the brush's damp peak is 0.82 of dry … | decision | Persson et al., Nature Materials 3, 2004; TU Darmstadt 1998; FAT 299 and Klempau 2004 | brush.rs |
| `DAMPING_X`, `DAMPING_Y` | 1000.0; 425.0 | Carcass damping against the deflection's rate, N/(m/s), longitudinal and lateral | source | Hochschule Regensburg 2009; Wheel Dynamics, DINAME 2007 | brush.rs |
| `CARCASS_X` | 450_000.0 | Longitudinal carcass stiffness at the calibration pressure, N/m | source | Schmeitz & Pacejka, VSD 48 S1, 2010, eqs. 17-20; MF 6.1; Veld 2008, Table 4.2 | brush.rs |
| `PDY3` | 2.4957 | MF 6.1 example, `PDY3` | source | MF 6.1 | camber.rs |
| `PDX3` | 0.94173 | MF 6.1 example, `PDX3` | source | MF 6.1 | camber.rs |
| `LOAD_EXPONENT` | 0.8 | Rated-load exponent on the annulus volume | source | etrto-2015-malinverni-standardisation | catalogue.rs |
| `VERTICAL_OVER_LOAD_PER_HEIGHT` | 4.3 | Vertical stiffness times sidewall height over the rated load | source | MF 6.1 | catalogue.rs |
| `PATCH_FILL` | 0.65 | The share of the contact pressure balance the patch's tread area takes, `f` in `a0 = fz0 /` | guess |  | catalogue.rs |
| `SIGMA_OVER_RADIUS` | 1.5 | The lateral carcass relaxation length over the outer radius, `σ = 1.5 R` | guess |  | catalogue.rs |
| `FLANGE` | 0.0175 | The height of a rim's flange over its bead seat, m | source | gent-walter-2006 | flat.rs |
| `CRUSHED_LAYER` | 0.0275 | The thickness of the crushed layer under the flange, m | source | kth-2015-rallycross-jump-simulation | flat.rs |
| `ROLLING_LOSS` | 0.02 | The rolling radius a tyre loses with all its air | source | IOP Conf. Ser. 252, 2017 | flat.rs |
| `RIM_OVER_TYRE` | 5.0 | The crushed layer's stiffness over the tyre's vertical stiffness | guess |  | flat.rs |
| `PINCH_ENERGY` | 220.0 | The crushed layer's energy at which the wall is cut, J | source | DOT 139 | flat.rs |
| `LEAK_TAU_SLOW`, `LEAK_TAU_FAST`, `LEAK_GAIN` | 20.0; 4.0; 2.0 | A pinch just over the limit leaks with this time constant, s, and a large one no faster than `LEAK_TAU_FAST` | guess |  | flat.rs |
| `RIM_FRICTION`, `RIM_WET_LOSS` | [0.5, 0.45, 0.55, 0.25, 0.5, 0.08, 0.4]; 0.3 | The rim's sliding friction on a surface by NGP's material class and, last, grass and other soil under class 5 | guess |  | flat.rs |
| `GRAVEL_DEPTH_LEVEL`, `DIRT_DEPTH_LEVEL`, `SNOW_DEPTH_LEVEL` | [(0.015, 1.0), (0.030, 0.96)]; [(0.009, 1.0), (0.020, … | The factor on a ground's grip at its loose layer's depth, linear between the two depths and held past them | decision |  | grip.rs |
| `GRAVEL_DAMP_LEVEL` | 1.0 / 0.925 | Gravel's level at damp over NGP's | decision | Moyer 1933; González 2015 | grip.rs |
| `HEAP_DEPTH` | 0.05 | The loose layer's depth, m, that heaps up whole ahead of a locked wheel | source | tyre-evidence.md`, "Straight braking" | grip.rs |
| `BERM_FROM` | 0.8 | The braking slip the berm starts to grow from | guess |  | loose.rs |
| `GRAVEL_ALPHA0_DEG` | 6.3 | Gravel's shear law reaches 1 - 1/e of the friction at this slip angle on dry deep gravel, degrees | source | TR-10-11 p. 18 | loose.rs |
| `GRAVEL_WET_ALPHA0_DEG` | 9.7 | The same on wet gravel | source | SAE 2010-01-0374 | loose.rs |
| `GRAVEL_DEPTH_ALPHA0_DEG` | [(0.009, 3.4), (0.0175, 4.8), (0.025, GRAVEL_ALPHA0_DEG)] | Dry gravel's α0, degrees, at NGP's loose layer depths, m | set to match | Gee-Clough & Sommer 1981; El-Razaz 1988; Metz 1993; Hindiyeh 2013 | loose.rs |
| `SNOW_HELD_LEVEL` | 0.40 | The share of snow's level the snow held in the tread carries | source | Baliga & Hiregoudar, Chalmers MSc 2018; Albinsson et al., AVEC'16, Fig. 7; Hjort et al., AVEC'24, Fig. 2b; Coupe WRC 2020 | loose.rs |
| `SNOW_HELD_STIFFNESS` | 0.14 | The held snow's share of the longitudinal slip stiffness | source | Baliga & Hiregoudar 2018 | loose.rs |
| `PFZ1` | 0.88241 | MF 6.1 example, `VERTICAL_STIFFNESS`'s pressure term | source | MF 6.1; Yoon & Kim 2021 | pressure.rs |
| `PPY1`, `PPY2` | 0.34039; 1.1056 | MF 6.1 example, the cornering stiffness against pressure and the pressure's share in the load that sets its … | source | MF 6.1 | pressure.rs |
| `PKY2`, `PKY4` | 3.313; 2.7364 | MF 6.1 example, the load shape of the cornering stiffness, which `PPY2` bends | source | MF 6.1 | pressure.rs |
| `LOAD_OVER_SET_LOAD` | 0.5 / 0.69 | The brush's `fz0` over the set's `Fz0`, so the load the cornering stiffness's pressure term is read at | source | tyre-catalogue.md`, "Reference point" | pressure.rs |
| `PPX1`, `PPX2` | -0.8733; 0.7035 | MF 6.1 example, the longitudinal slip stiffness against pressure, linear and quadratic | source | MF 6.1 | pressure.rs |
| `PCFY3` | 0.69715 | MF 6.1 example, the lateral carcass stiffness against pressure | source | MF 6.1 | pressure.rs |
| `QSY8` | -0.4 | MF 6.1 example, the rolling resistance against pressure, `(p / p0)^QSY8` | source | MF 6.1 | pressure.rs |
| `FLAT_ROLLING` | 0.06 | The rolling resistance coefficient of a tyre with no air | guess | SAE 2017-01-1427 | pressure.rs |
| `DPI_LIMIT` | 0.5 | The range of `dpi` the factors are held to | guess |  | pressure.rs |
| `TYRE_SHARE` | 0.5 | The share of the patch's friction power that goes into the tyre | source | arXiv 2407.12989; VSD 2022, Table 3 | thermal.rs |
| `RUBBER_CONDUCTIVITY` | 0.25 | The tread rubber's thermal conductivity, W/(m·K) | source | Gent & Walter, The Pneumatic Tire, NHTSA DOT HS 810 561, 2006, ch. 1; PhD Surrey 2016 | thermal.rs |
| `AIR_CONDUCTIVITY`, `AIR_VISCOSITY` | 0.0257; 1.51e-5 | Air at 20 °C | source | textbook: dry air | thermal.rs |
| `STILL_AIR` | 10.0 | A standing tyre's cooling in still air, W/(m²·K) | source | textbook: Holman, Heat Transfer | thermal.rs |
| `WET_WEAR_RELIEF` | 0.3 | The share of the abrasion a wet road takes away, at wetness 1 | guess | arXiv 2503.19494 | tread.rs |
| `HOT_WEAR` | 0.02 | The abrasion a tread over its window's top gains per kelvin | guess |  | tread.rs |
| `WEAR_GRIP_LOSS` | 0.10 | The grip a tread worn out has lost of a new one's, a guess | guess |  | tread.rs |
| `AMBIENT` | 293.15 | The air's temperature where a stage gives none, K | guess |  | tread.rs |
| `ROAD_OVER_AIR` | 10.0 | The road's temperature over the air's where a stage gives none, K | source | VSD 2022, Table 2 | tread.rs |
| `START_C` | 35.0 | Maximum artificial heating at a stage start, °C | source | WRC Sporting Regulations 13.1.3 | tread.rs |
| `RUBBER_DENSITY` | 1052.0 | The tread rubber's density, kg/m³ | source | Polymers 15 2023 | tread.rs |
| `TREAD_SPECIFIC_HEAT`, `CARCASS_SPECIFIC_HEAT` | 2400.0; 1600.0 | The tread's specific heat, J/(kg·K), and the carcass's | source | VSD 2022, Table 2 | tread.rs |
| `GROOVE_SHARE` | 0.17 | The share of the tread band's area the grooves take, from the tread rule of the FIA 2006 | source | FIA 2006 | tread.rs |
| `SKIN` | 0.0005 | The skin's thickness, m | guess |  | tread.rs |
| `BAND_DENSITY`, `SIDEWALL_DENSITY` | 20.2; 5.9 | The areal densities of a tyre's tread band and sidewall, kg/m² | source | Gent & Walter, ch. 10 | tread.rs |
| `ROAD_CONDUCTION` | 12_000.0 | The road's conduction coefficient over the patch, W/(m²·K) | source | VSD 2022, Table 2 | tread.rs |
| `ROAD_SHARE` | 0.55 | The share of the patch that conducts to the road | source | VSD 2022, Table 2, eq. 14 | tread.rs |
| `TREAD_CARCASS_CONDUCTION` | 218.1 | The conductance between the tread and the carcass per tread area, W/(m²·K) | source | west-e-thesis-2020 | tread.rs |
| `RIM_SHARE` | 0.4 | The share of the brake disc's radiation that reaches the rim and through it the tyre's carcass and gas | set to match | Stefanelli et al., Vehicles 6 2024; pirelli-ra-asphalt-pdf; tyre-catalogue.md` "Tread deformation" | tread.rs |
| `WET_COOLING` | 0.8 | A wet road's extra cooling of the tread over a dry one, per unit wetness, on both the road's conduction and … | set to match | Ejsmont et al. 2015 | tread.rs |
| `TREAD_TAN_DELTA` | 0.25 | The tread rubber's loss tangent, tan δ, at its working temperature | guess | US 12,371,552; B2, 2025; US 5,239,009; US 8,071,668 | tread.rs |
| `ROLLING_RESISTANCE` | [0.0095, 0.018, 0.0095, 0.015, 0.02, 0.0095, 0.05] | Rolling resistance coefficient per material class, and at `GRASS` grass, for `Force::rolling_moment` | guess | eu-2020-740-tyre-labelling-regulation; mytyres-yokohama-a052-eu-label; jansson-2022-kth-rolling-resistance-literature; CRREL TR-10-11, 2010, p. 6; Wong Table … | wheel.rs |
| `ROLLING_SPEED` | [5.184e-7, 0.0, 5.184e-7, 0.0, 0.0, 5.184e-7, 0.0] | The speed term of the rolling resistance per material class, per² | source | SAE J2452; Ground Vehicles, eq. 1.1 | wheel.rs |
| `ROLLING_OVER_FREE` | 3.05 / std::f64::consts::PI | The radius a tyre rolls on over its unloaded one where its type states none | source | Standards Manual 2005 | wheel.rs |
| `DENSITY` | 1300.0 | kg/m³, NGP's gravel material 17 | the game's |  | wheel.rs |
| `COMPLIANCE` | 1.5e-7 | m/Pa, inferred | inferred |  | wheel.rs |
| `MAX_SPEED` | 8.0 | m/s, set to match the ramp and the slides | set to match |  | wheel.rs |

## Car

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `REQUEST_DWELL` | 0.5 | The least time between two gear requests of the automatic gears, s | guess |  | aids.rs |
| `STANDSTILL` | 0.5 | The speed under which the car counts as standing, m/s | guess |  | aids.rs |
| `TAKE_UP_RATE` | 5.0 | How fast the clutch may take up, per second, as a share of its capacity | guess |  | aids.rs |
| `LOCK_SLIP` | [0.7, 0.95] | The share of the engine speed the gearbox input must reach for the aid to lock the clutch, `[from, to]` of … | guess |  | aids.rs |
| `LOCK_INPUT` | [0.7, 1.0] | The gearbox input speeds, as shares of idle, between which the lock fades in | guess |  | aids.rs |
| `UPSHIFT_AT_LIMIT` | 0.97 | An engine this close to its rev limit is shifted up whatever the gear's race shift point is | guess |  | aids.rs |
| `DOWNSHIFT_OF_PEAK` | 0.6 | A downshift waits for the engine to fall under this share of the speed of peak torque | guess |  | aids.rs |
| `DOWNSHIFT_OF_LANDING` | 0.9 | A downshift point is held under this share of the speed the engine lands at after the upshift out of the gear … | guess |  | aids.rs |
| `AMBIENT_C` | 20.0 | The air's temperature where a stage gives none, °C | guess |  | air.rs |
| `START_C` | 175.0 | The discs' temperature at the start, °C | guess |  | brakes.rs |
| `IRON_DENSITY` | 7220.0 | Grey cast iron's density, kg/m³ | source | textbook: FC250 brake iron | brakes.rs |
| `INNER_OVER_OUTER` | 0.65 | The ring's inner radius over its outer | source | msmotorsport-ap-cp4542-355x32-disc | brakes.rs |
| `MEAN_THICKNESS` | 0.0145 | A vented disc's mean metal thickness, m, where the spec has no mass | source | msmotorsport-ap-cp4542-355x32-disc | brakes.rs |
| `AIR_K`, `AIR_NU` | 0.0263; 1.6e-5 | Air at 20-60 °C | source | textbook: dry air | brakes.rs |
| `H_NATURAL` | 10.0 | Natural convection's floor, W/m²K | guess |  | brakes.rs |
| `EMISSIVITY` | 0.5 | A cast iron disc's emissivity | source | mdpi-2020-disc-brakes-aero-thermal | brakes.rs |
| `VENT_FACTOR` | 2.0 | A vented disc's total convective cooling over its outer faces' own | guess |  | brakes.rs |
| `PAD_CURVE` | [(20.0, 0.80), (150.0, 0.90), (250.0, 1.0), (700.0, 1.0), … | The pad's friction against disc temperature, as a share of the spec's `pad_friction`, taken as the maker's … | guess | mdpi-2023-brake-pad-temperature-friction | brakes.rs |
| `PATCH_LENGTH` | 0.14 | The length of ground a tyre averages the bumps over, m | inferred |  | car.rs |
| `MAX_SHIFT`, `MAX_TURN` | 0.02; 0.08 | Guessed small-motion limits for the running model | guess |  | compliance.rs |
| `TOP_MOUNT_DEFORM` | 0.05 | How far a top mount moves along each of its two axes at full damage, m | the game's |  | damage.rs |
| `STEERING_ROD_SHORTENING` | 0.015 | How much a steering rod shortens at full damage, m | the game's |  | damage.rs |
| `WOBBLE_TILT` | 0.07 | The largest tilt of a wobbling axle, rad, at a hub damage of one half or more (the game's | the game's |  | damage.rs |
| `CONTROL_ARM_BEND` | [0.06, 0.02] | How far a bent control arm leaves the lower ball joint from its place at full damage, m, back and inboard | guess |  | damage.rs |
| `FOLD` | [0.25, 0.2] | How far the wheel of a broken control arm folds, rad | guess |  | damage.rs |
| `GEARBOX_BAND` | 10_000.0 | The torque a gearbox holds a gear against when it is whole, N·m | the game's |  | damage.rs |
| `FALLBACK_BUMP_STOP_LENGTH`, `FALLBACK_DROOP_STOP_LENGTH` | 0.14; 0.32 | Fallbacks for a car whose core states no strut terms at all | the game's |  | defaults.rs |
| `HANDBRAKE_OVER_REAR_SERVICE` | 3.0 | The handbrake's rear-axle torque over the rear service brakes' at a full pedal on the car's own balance, … | guess |  | defaults.rs |
| `SPRING_BASE` | 0.75 | A live axle's springs' spacing over its track where the core states none | guess |  | defaults.rs |
| `FALLBACK_BUMP_STOP_RATE` | 80_000.0 | Bump-stop rate, N/m along the strut, where the corner gives none | guess |  | defaults.rs |
| `SPRING_RATE`, `SPRING_RATE_TARMAC` | 30_000.0; 55_000.0 | Fallbacks at the wheel for a corner whose core gives no spring or damper, and for an axle whose core gives no … | source | vehicle-dynamics-evidence.md` "Wheels, brakes, suspension, steering"; peugeot-sport-2021-208-rally4-user-guide; globalmotorsport-peugeot-citroen-rally-springs; … | defaults.rs |
| `BUMP_DAMPING`, `REBOUND_DAMPING` | 4_500.0; 6_500.0 | Damping, N·s/m at the wheel, one rate each way | guess | kth-2011-wrc-damper-model-ohlins-tpx; kth-2015-rallycross-jump-simulation | defaults.rs |
| `ANTI_ROLL_STIFFNESS_GRAVEL`, `ANTI_ROLL_STIFFNESS_TARMAC` | 17_000.0; 40_000.0 | Roll stiffness of an axle's anti-roll bar, N·m/rad, by the variant's surface, where the core states no bar | guess | peugeot-sport-2021-208-rally4-user-guide | defaults.rs |
| `UNSPRUNG_MASS` | 45.0 | Unsprung mass per corner, kg, where the core gives none | source | oz-racing-2026-rally-motorsport-wheels; hoosier-2023-gravel-rally-tyre-sizing; apracing-2019-brake-calipers; beissbarth-1999-in-situ-shock-absorber-test-patent | defaults.rs |
| `TYRE_DAMPING_RATIO` | 0.05 | The tyre's vertical damping as a fraction of critical against the hub's mass at the tyre's secant stiffness … | guess | salem-2018-quarter-car | defaults.rs |
| `STEERING_ARM` | 0.08 | Steering-arm length, m, of the straight table | guess |  | defaults.rs |
| `CLUTCH_CAPACITY_FACTOR` | 1.6 | Clutch capacity as a multiple of the engine's peak torque, where the core states no … | source | citroen-racing-c3-rally2-tech-sheet; luk-clutch-course | defaults.rs |
| `CLUTCH_BITE_START`, `CLUTCH_BITE_END` | 0.55; 0.85 | The clutch pedal's bite-point curve, as pedal-released fractions | source | luk-clutch-course; linkoping-2014-dry-clutch-modeling | defaults.rs |
| `STUB_INERTIA` | 0.002 | What a broken driveshaft leaves turning in the differential, kg m² | guess |  | defaults.rs |
| `STALL_SPEED_FRACTION` | 0.4 | The engine dies when the clutch drags it under this share of its idle speed | guess |  | defaults.rs |
| `PUSH_START_FRACTION` | 0.5 | The wheels turning a dead engine over this share of its idle speed start it | guess |  | defaults.rs |
| `CRANKING_SPEED` | 250.0 * std::f32::consts::TAU / 60.0 | The starter turns a dead engine over, on the player's ignition, until it reaches this speed, rad/s, and the … | source | turboford.org | defaults.rs |
| `STARTER_TORQUE_FRACTION` | 0.4 | The starter's torque as a share of the engine's peak | guess |  | defaults.rs |
| `STARTER_HOLD_FROM`, `STARTER_HOLD_TO` | 0.5; 2.5 | The starter cranks once the ignition has been held longer than this, s, and while the hold is at most … | the game's |  | defaults.rs |
| `BREAKAWAY_SPEED` | 5.0 | A dead engine holds the car up to its breakaway torque at rest, falling to its turning friction at this … | guess |  | defaults.rs |
| `SHIFT_BLIP_GAIN` | 0.008 | Downshift blip gain, throttle per rad/s of speed error to the target gear's gearbox speed | guess |  | defaults.rs |
| `FALLBACK_BRAKE_COEFFICIENT`, `FALLBACK_TORQUE_CUT`, `FALLBACK_INLET_AREA` | 0.25; 0.5; 0.0018 | Fallbacks for an engine whose core lacks the figures | the game's |  | defaults.rs |
| `SHIFT_LATENCY`, `GEAR_DISENGAGE`, `GEAR_ENGAGE` | 0.05; 0.08; 0.12 | Shift times, s, where the core gives none and states no gearbox kind | guess |  | defaults.rs |
| `HAND_SHIFT_CLUTCH`, `HAND_SHIFT_THROTTLE` | 0.5; 0.2 | A gear the lever selects is the driver's own shift, without the phases above, while the clutch carries less … | guess |  | defaults.rs |
| `WHEEL_FORM_FACTOR`, `WHEEL_ASSEMBLY_MASS`, `WHEEL_ASSEMBLY_RADIUS`, `WHEEL_HUB_INERTIA` | 0.6; 22.3; 0.322; 0.1 | Where the core states no wheel spin inertia | source | zegelaar-1998-tyre-dynamic-response; tno-2016-wltp-correction-algorithms; oz-racing-2026-rally-motorsport-wheels; hoosier-2023-gravel-rally-tyre-sizing; … | defaults.rs |
| `EFFICIENCY_FWD`, `EFFICIENCY_RWD`, `EFFICIENCY_AWD` | 0.94; 0.92; 0.89 | Driveline efficiency, engine to wheels, where the core gives none, by layout | source | yan-2019-manual-transmission-efficiency-torque; patel-2012-manual-transmission-power-losses; kakavas-2016-hypoid-axle-efficiency; … | defaults.rs |
| `WING_DRAG` | 0.074 | Drag area of the downforce devices per square metre of lift area squared, 1/m² | set to match | SAE 2004-01-3508; tyre-evidence.md` "The experimental profiles' aero" | defaults.rs |
| `NGP_DOWNFORCE_LEVEL` | 0.5 | The share of an NGP file's downforce the real cars have, both axles, the balance kept, inferred from telemetry | inferred | tyre-evidence.md` "The files' downforce against these" | defaults.rs |
| `AWD_LOSS` | 0.17 | The loss from engine to road of a four-wheel-drive car, as a share of the engine's torque, where the source … | decision | engine-model.md` "Wheel power" | defaults.rs |
| `TYRE_WIDTH` | 0.20 | Tread width, m, where a car's core states no tyre width | guess |  | defaults.rs |
| `VISCOUS_EXPONENT` | 0.5 | How a viscous coupling's torque rises with the speed difference, `T ~ dw^this`, where the core rates it | source | r3vlimited-2020-bmw-325ix-viscous-coupler-bench | defaults.rs |
| `VISCOUS_TIME_S` | 3.0 | Viscous diff coefficient per unit of, s | guess |  | defaults.rs |
| `BODY_OVERHANG` | 0.40 | The body's collision box, built from the wheels at init | guess |  | defaults.rs |
| `BODY_CLEARANCE` | 0.25 | The box's floor over the tyres' contact level at init, m | guess |  | defaults.rs |
| `BODY_HEIGHT` | 1.40 | The box's roof over the tyres' contact level at init, m | guess |  | defaults.rs |
| `SIDE_CD` | 1.1 | The side drag coefficient over the side area | source | Fluid-Dynamic Drag, ch. 3 | defaults.rs |
| `SIDE_FILL` | 0.75 | The share of the body box's side a car's profile fills | inferred |  | defaults.rs |
| `T_OPEN` | 361.15 | ---- The thermostat The thermostat begins to open, K | source | autopartspro.co.uk | heat.rs |
| `T_FULL` | 374.15 | The thermostat is fully open, K | source | autopartspro.co.uk | heat.rs |
| `T_FAN`, `FAN_BAND` | T_FULL - 3.0; 5.0 | The cooling fan comes on over 5 K from this, K | guess |  | heat.rs |
| `FAN_SPEED` | 3.0 | The fan's air through the core, m/s | guess |  | heat.rs |
| `HEAT_SHARE` | 0.27 | ---- Heat in The share of the fuel's energy that goes to the coolant and the oil | source | Heywood 1988, pp. 674-675 | heat.rs |
| `OIL_SHARE` | 0.10 | The oil's share of that heat | guess |  | heat.rs |
| `MOTORED_SHARE` | 0.5 | A fuel-cut engine drags the car and heats itself | guess |  | heat.rs |
| `BRAKE_EFFICIENCY` | 0.30 | The brake efficiency a model with no fuel flow is taken to have, to get the fuel's power from the engine's | guess |  | heat.rs |
| `METAL_HEAT_CAPACITY` | 200.0 | ---- Masses and sizes, per kW of peak power The engine metal that follows the coolant's temperature, J/K per … | guess |  | heat.rs |
| `COOLANT_MASS` | 0.03 | The coolant, kg per kW | guess |  | heat.rs |
| `COOLANT_CP` | 3400.0 | The coolant's specific heat, J/kgK | source | textbook: a 50/50 mix of glycol and water | heat.rs |
| `OIL_MASS` | 0.025 | The oil, kg per kW | guess |  | heat.rs |
| `OIL_CP` | 2000.0 | The oil's specific heat, J/kgK | source | textbook: engine oil at 100 °C | heat.rs |
| `OIL_METAL_HEAT_CAPACITY` | 100.0 | The sump, filter and bearing metal that follow the oil, J/K per kW | guess |  | heat.rs |
| `RADIATOR_FACE` | 2.0e-3 | The radiator core's face, m2 per kW | guess |  | heat.rs |
| `DESIGN_NTU`, `DESIGN_FACE_SPEED` | 0.75; 10.0 | The core's NTU at `DESIGN_FACE_SPEED` | guess |  | heat.rs |
| `UA_FLOW_EXPONENT` | 0.6 | The core's conductance follows the air's flow to this power, so NTU goes with the flow to the -0.4 | source | textbook: the air side's film coefficient over Re^0.6 on a compact core | heat.rs |
| `RAM_RATIO` | 0.3 | The ram air at the core is this share of the car's speed | guess |  | heat.rs |
| `BODY_CONDUCTANCE` | 0.12 | The engine's outside, W/K per kW | guess |  | heat.rs |
| `OIL_COOLANT_CONDUCTANCE` | 0.6 | The oil to the coolant through the oil-water exchanger, W/K per kW | guess |  | heat.rs |
| `OIL_COOLER_CONDUCTANCE` | 1.0 | The oil cooler to the air at the design face speed, W/K per kW | guess |  | heat.rs |
| `OIL_OPEN`, `OIL_FULL` | 358.15; 373.15 | The oil cooler's thermostat opens over this band, K | guess |  | heat.rs |
| `AIR_DENSITY`, `AIR_CP` | 1.2; 1005.0 | The air's density, kg/m³, and specific heat, J/kgK | source | textbook: dry air at 20 °C | heat.rs |
| `CAP_PRESSURE` | 1.1e5 | ---- Losses The coolant system's cap, Pa over the air | guess |  | heat.rs |
| `RADIATOR_HOLE` | 3.0e-5 | A radiator hole at the full damage word's area, m2 | guess |  | heat.rs |
| `RADIATOR_SPLIT` | 0.3 | The radiator's damage word under which the core is bent, not split, and loses rejection only | guess |  | heat.rs |
| `COOLANT_DENSITY` | 1070.0 | The coolant's density, kg/m3 | source | textbook: a 50/50 mix of glycol and water | heat.rs |
| `DISCHARGE` | 0.6 | The hole's discharge coefficient | source | textbook: a sharp-edged orifice | heat.rs |
| `T_BOIL` | 402.15 | The coolant's boiling point at the cap's pressure, K | source | textbook: a 50/50 mix at 2.1 bar absolute, 129 °C | heat.rs |
| `BOIL_HEAT` | 2.1e6 | What a kilogram of coolant takes to boil off, J/kg | guess |  | heat.rs |
| `LEVEL_FULL`, `LEVEL_DRY` | 0.85; 0.35 | The coolant level above which the radiator is full, and under which the pump takes air and the block is dry | guess |  | heat.rs |
| `OIL_LEAK` | 0.075 | The oil's hole at the damage word's lost pressure of 1, kg/s | guess |  | heat.rs |
| `T_DERATE`, `DERATE_LOSS` | 383.15; 0.6 | ---- Consequences The ECU derates over this coolant temperature, K, to the loss `DERATE_LOSS` of the … | guess |  | heat.rs |
| `T_FAIL`, `T_OIL_FAIL` | 423.15; 453.15 | The block's limit, K, and the oil's, K | guess |  | heat.rs |
| `SUPPLY_OK`, `SUPPLY_DRY` | 0.5; 0.15 | The oil supply at which bearings begin to starve and at which they run dry | guess |  | heat.rs |
| `DRY_FRICTION`, `DRY_SECONDS` | 0.15; 60.0 | A dry crank's friction as a share of the peak torque, and how long it runs dry before the bearings go, s | guess |  | heat.rs |
| `PUMP_PRESSURE` | 1.5 * 60.0 / (1000.0 * std::f32::consts::TAU) | ---- The oil pressure gauge | guess |  | heat.rs |
| `RELIEF_PRESSURE` | 4.7 | The relief valve's pressure, bar | guess |  | heat.rs |
| `OIL_REFERENCE`, `OIL_THINNING` | 368.15; 50.0 | The oil's temperature the pump's pressure is given at, K, and the kelvins that thin or thicken it e-fold | guess |  | heat.rs |
| `ARCH_RUB` | 500.0 | The torque a wheel folded into its arch rubs with, N m | guess |  | solve.rs |
| `TOP_MOUNT_HEIGHT` | 0.6 | How high a strut's top mount stands over its lower ball joint, m | the game's |  | kinematics.rs |
| `STEEPEST_PATH` | 1.6 | The steepest path of a double wishbone's wheel that is a pose of the axle and not its arms or its tie rod … | guess |  | kinematics.rs |
| `LINK_GIVE` | 0.015 | The most a live axle's links may miss their joints by anywhere in its travel, m | guess |  | kinematics.rs |
| `ARM_STRENGTH` | 32.0 | The most an arm carries across the car before it bends, N per kg of the car's mass | guess |  | obstacle.rs |
| `GIVE_MAX` | 0.15 | How far the wheel moves back in the body before it is against it and the body takes the push, m | guess |  | obstacle.rs |
| `GIVE_RETURN` | 1.0 | How fast a wheel nothing pushes comes back from its give, m/s | guess |  | obstacle.rs |
| `FRICTION` | 0.6 | The tyre's and the rim's sliding friction on rock, kerb and wood | guess |  | obstacle.rs |
| `STEP` | 0.007 | The public physics step the tests run at | the game's |  | support.rs |
| `LAUNCH_REV_FRACTION` | 0.72 | The launch revs as a share of the rev limit | guess |  | support.rs |
| `MIN_GROUND_COS` | 0.5 | The steepest face a wheel stands on | guess |  | suspension.rs |
| `STRAP_RATE` | 1.0e6 | The droop strap's rate along the element, N/m | guess |  | suspension.rs |
| `LEFT_IN_TRACK` | 0.1 | The share of the water's depth left in a cleared path | guess | NTRS 19660021919 | wake.rs |

## Engine

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `DT` | 1.0 / 720.0 | NGP's step, s | the game's |  | bench.rs |
| `DT` | 1.0 / 720.0 | The calibration's step, s | the game's |  | calibrate.rs |
| `PER_CYLINDER_BORE` | 0.045 | A throttle per cylinder of unknown size is at least 45 mm | guess |  | calibrate.rs |
| `PI_ETA_IG`, `PI_CAP` | 0.38; 3.5 | The boost target's assumptions | guess |  | calibrate.rs |
| `RESTRICTOR_MARGIN` | 0.95 | The restrictor's flow margin | inferred |  | calibrate.rs |
| `WASTEGATE_PORTS` | 3.0 | The wastegate's port in nozzles | inferred |  | calibrate.rs |
| `DRIVE_RATIO_MAX` | 2.0 | The largest exhaust over intake manifold pressure at steady WOT | inferred |  | calibrate.rs |
| `GRID` | 250.0 | K's grid between the knots, rpm | inferred |  | calibrate.rs |
| `ETA_BAND` | (0.30, 0.55) | The implied η_ig·η_v's plausible band | guess |  | calibrate.rs |
| `TURBO_FRICTION_MAX` | 1.0 | A turbo's friction scale at most | source | SAE 2003-01-0725 | calibrate.rs |
| `ETA_FUEL_AIR` | [(6.0, 0.344), (8.0, 0.383), (9.5, 0.400), (11.0, 0.419)] | The fuel–air cycle's indicated efficiency at φ 1/λ = 1.136 | source | Heywood fig. 5-9 | calibrate.rs |
| `IDLE_GAIN` | 2.0 | The idle governor's gain, N·m per rad/s of speed error | guess |  | curve_model.rs |
| `IDLE_MAX_FRACTION` | 0.35 | The idle hold's most torque, as a share of peak torque | guess |  | curve_model.rs |
| `IDLE_PEDAL` | 0.05 | The throttle under which the idle hold acts | guess |  | curve_model.rs |
| `FRICTION_FADE` | 5.0 | Friction fades in over this speed, rad/s, as in `realistic` | inferred |  | curve_model.rs |
| `SPARK_C` | 2.8e-4 | Spark torque ratio η_ign = max(0, 1 − 2.8e-4·Δθ²), Δθ degrees from MBT | source | US 6363317 | ecu.rs |
| `IDLE_RETARD`, `IDLE_ADVANCE_ROOM`, `IDLE_RETARD_ROOM` | 27.0; 10.0; 15.0 | Idle | source | arXiv 2012.02859; US 7418943 | ecu.rs |
| `IDLE_AIR_HZ`, `IDLE_SPARK_HZ` | 0.5; 3.0 | The idle loops' bandwidths, Hz | inferred |  | ecu.rs |
| `IDLE_AIR_MAX_LIFT` | 0.10 | The idle air's ceiling, the plate's area at 10 % position | source | hpacademy.com | ecu.rs |
| `IDLE_BAND` | 800.0 | The idle loops run with the pedal closed below idle + 800 rpm | inferred |  | ecu.rs |
| `IDLE_INTEGRATE` | 100.0 | The idle air loop integrates below idle + 100 rpm | inferred |  | ecu.rs |
| `ANTI_STALL_FULL`, `ANTI_STALL_ZERO` | 300.0; 0.5 | Anti-stall | guess |  | ecu.rs |
| `PEDAL_CLOSED`, `DFCO_ON`, `DFCO_OFF` | 0.02; 800.0; 300.0 | Overrun fuel cut | guess | stealth316.com; msextra.com | ecu.rs |
| `OVERRUN_P`, `OVERRUN_RPM` | 0.2; 3000.0 | The overrun air | set to match |  | ecu.rs |
| `OVERRUN_TAU` | 0.5 | The overrun air's decay once the cut ends, s | inferred |  | ecu.rs |
| `IDLE_FLOOR_P` | 0.1 | The idle loop's least air over idle with the fuel on | guess |  | ecu.rs |
| `LIMITER_RANGE`, `LIMITER_FUEL` | 200.0; 100.0 | Rev limiter, Link's convention | source | hpacademy.com | ecu.rs |
| `FIRE_RPM` | 150.0 | No combustion below this speed, rpm | source | turboford.org | ecu.rs |
| `START_PEDAL`, `START_RPM`, `START_RIM`, `START_BODY` | 0.9; 0.6; 0.5; 1.0 | Launch control, once armed on cars whose class ran anti-lag | guess |  | ecu.rs |
| `ALS_AIR_END`, `ALS_SPARK_FADE`, `ALS_RUNOUT`, `ALS_ARM`, `ALS_LIFT`, `ALS_REARM`, `ALS_TIMEOUT`, `ALS_AREA`, `ALS_RETARD`, `ALS_TRIM`, `ALS_CUT`, `ALS_BOOST`, `ALS_BURN`, `ALS_FADE` | 0.12; 0.20; 0.5; 0.45; 0.1; 0.3; 3.0; 0.2; 60.0; 0.2; 0.3; … | The anti-lag map, a guess | guess |  | ecu.rs |
| `ETB_TAU`, `ETB_TRAVEL` | 0.03; 0.04 | The electronic throttle | guess | Gorzelic 2012 | ecu.rs |
| `C_D_SINGLE` | 0.80 | One throttle's discharge coefficient | inferred |  | engine.rs |
| `C_D_PER_CYLINDER` | 0.85 | The discharge coefficient of a throttle per cylinder | guess |  | engine.rs |
| `V_IM_SINGLE`, `V_IM_TURBO`, `V_BOOST` | 0.8; 1.0; 2.0 | Manifold volume over displacement | guess |  | engine.rs |
| `ETA_V_TURBO` | 0.95 | A turbo's volumetric efficiency | guess |  | engine.rs |
| `NA_BACK_PRESSURE` | 0.15e5 | NA exhaust back pressure p_a + 0.15 bar·(W/W_rated)² | guess |  | engine.rs |
| `GAMMA_RESIDUAL` | 1.3 | The residual gas's ratio of specific heats in the ideal-cycle η_v | guess |  | engine.rs |
| `FRICTION_FADE` | 5.0 | Below this speed friction and pumping fade to 0 with the speed's sign | inferred |  | engine.rs |
| `VALVE_LOSS` | 3.0 | The valves' flow loss constant, Pa·s²/m² | source | SAE 2003-01-0725; SAE 890836 | friction.rs |
| `HOLD_PRESSURE` | 1.28e4 | The highest crank torque of a cylinder closed at half stroke at 1 atm and pushed up to its top, over its … | inferred |  | friction.rs |
| `R` | 287.0 | The gas constant of air, J/(kg·K) | source | textbook: dry air | gas.rs |
| `CP_AIR` | 1005.0 | c_p of air, J/(kg·K) | source | textbook: dry air | gas.rs |
| `KAPPA_AIR` | 0.4 / 1.4 | (γ − 1)/γ of air, γ = 1.4 | source | textbook: dry air | gas.rs |
| `CP_EXHAUST`, `KAPPA_EXHAUST` | 1150.0; 0.33 / 1.33 | c_p of exhaust gas, J/(kg·K), and its/γ, γ = 1.33 | source | Heywood 1988 | gas.rs |
| `LHV`, `AFR` | 43.4e6; 14.7 | Gasoline's lower heating value, J/kg, and stoichiometric air-fuel ratio | source | textbook: gasoline | gas.rs |
| `LAMBDA` | 0.88 | The full-load λ | guess | x-engineer.org | gas.rs |
| `PI_LINEAR` | 0.98 | Above this ratio Ψ is a line to 0 at Π = 1, so its slope stays finite near equal pressures | inferred |  | gas.rs |
| `THETA_CLOSED`, `COS_CLOSED` | 7.0; 0.992_546_151_641_322 | The closed plate's angle, degrees, and its cosine | source | US 6591667 | gas.rs |
| `VOLUME` | 0.3 | The runner's volume from the plate to the valve over the cylinder's displacement | guess |  | runner.rs |
| `STROKE` | 0.25 | The share of the cycle a cylinder draws in | inferred |  | runner.rs |
| `DROOP`, `W0`, `SURGE_BAND` | 0.6; 0.7; 0.05 | The speed line's droop a and the flow of its peak w0, of W/(W*·ν) | guess |  | turbo.rs |
| `ETA_C_MAX`, `ETA_C_EDGE`, `ETA_C_MIN` | 0.75; 0.15; 0.4 | Compressor efficiency over flow only | guess |  | turbo.rs |
| `OMEGA_STAR` | 15_000.0 | The reference rotor's design shaft speed, rad/s | guess |  | turbo.rs |
| `ETA_T` | 0.65 | The turbine's efficiency, turbine and bearings' mechanical losses apart | guess |  | turbo.rs |
| `INERTIA` | 1.7e-5 | Shaft inertia, kg·m² | source | Perge 2017; Chung 2016 | turbo.rs |
| `PI_REF`, `W_REF` | 2.0; 0.15 | The reference rotor's design point | guess |  | turbo.rs |
| `LOSS_A`, `LOSS_B` | 0.002; 2.5e-6 | Bearing losses | source | Chung 2017; Perge 2017 | turbo.rs |
| `INTERCOOLER` | 0.7 | The intercooler's effectiveness | guess |  | turbo.rs |
| `RESTRICTOR_CD`, `RESTRICTOR_LOSS` | 0.95; 0.2 | The restrictor's discharge coefficient and its loss k_r at choke | guess |  | turbo.rs |
| `TAU_EXHAUST` | 0.3 | The exhaust temperature's lag, s, first order | guess |  | turbo.rs |
| `T_EM_IDLE` | 793.15 | The exhaust's temperature at no flow, K, from which it rises in line with the flow | inferred |  | turbo.rs |
| `T_EM_RATED` | 1223.15 | The exhaust's temperature at the rated flow, K | guess |  | turbo.rs |
| `T_EM_MAX` | 1423.15 | The most the exhaust reaches, K | guess |  | turbo.rs |
| `T_EM_MOTORED` | 573.15 | What cylinders that pump air without burning it leave it at, K | inferred |  | turbo.rs |
| `RETARD_EXHAUST` | 0.5 | Half the work the spark's retard takes reaches the turbine | inferred |  | turbo.rs |
| `TAU_WASTEGATE`, `WASTEGATE_BAND`, `WASTEGATE_TI`, `WASTEGATE_TD`, `SPRING_BAND`, `TAU_SPRING` | 0.125; 1.0e5; 0.5; 0.08; 0.5e5; 0.01 | The wastegate | guess | Gorzelic 2012; Thomasson 2014 | turbo.rs |
| `AIM_OPEN_RATIO` | 0.95 | The plate's pressure ratio p_im/p_b where it stops controlling the air | inferred |  | turbo.rs |
| `BOV_OPEN`, `BOV_FULL`, `BOV_EMPTY` | 0.3e5; 0.4e5; 0.1 | The blow-off valve opens over 0.3–0.4 bar across the throttle and empties the boost pipe in about 0.1 s | inferred |  | turbo.rs |

## Body hits

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `SAMPLE_SPACING` | 0.5 | The spacing of the sample points along a hull's edges and over its faces, m | guess | physical-car.md` "Body contacts" | body.rs |
| `STIFFNESS` | 0.70e6 | The stiffness per metre of contact width, N/m² | source | jsheld-2017-frontal-crush-stiffness-trends | crush.rs |
| `EDGE` | 0.28 | The width the edges add, m, set to match a 0.219 m pole | set to match | brown-1995-festiva-rigid-pole-tests | crush.rs |
| `POLE_STIFFNESS` | STIFFNESS * (0.219 + EDGE) | The stiffness of the pole tests' hit, N/m | source | brown-1995-festiva-rigid-pole-tests | crush.rs |
| `SPRINGBACK` | 0.05 | The crush that springs back, m | source | brown-1995-festiva-rigid-pole-tests | crush.rs |
| `FLOOR` | 0.5 | A ground face looking up more than this is a floor | guess |  | find.rs |
| `GRAZE` | 0.05 | A solid's side the body reaches past by no more than this is only grazed, m | guess |  | find.rs |
| `SHEET_GAP` | 0.05 | How far below a ground ceiling a floor looking back up still makes the pair one road sheet, m | guess |  | find.rs |
| `PRELOAD` | 52.0e3 | The force per metre of contact width before a structure yields, N/m | source | jsheld-2017-frontal-crush-stiffness-trends | give.rs |
| `RELATIVE` | 0.95 | An edge axis wins over the best face axis only when its overlap is under this fraction of the face's, less … | guess |  | manifold.rs |
| `ABSOLUTE` | 1e-4 | The absolute slack of that rule and of the choice between the two hulls' faces, m | guess |  | manifold.rs |
| `REACH` | 1e-5 | Clipped points above the reference face by more than this are not in contact, m | guess |  | manifold.rs |
| `TURN` | 0.966 | Two faces turned from each other by less than this angle's cosine are one ground to a tyre | guess |  | slope.rs |
| `RESTITUTION` | [(5.0, 0.2), (13.0, 0.15), (21.0, 0.08)] | The coefficient of restitution by closing speed | source | monson-1997-planar-restitution-thesis; ircobi-2023-low-speed-restitution | solve.rs |
| `SHOULDER` | 0.17 | A flat face turned less than this from the tread is the tread's to meet | guess |  | wheel.rs |

## Damage

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `LEAST` | 1.0 / 1.1 | The smallest `threshold x pinch` a draw can turn into a cut | the game's |  | puncture.rs |
| `IMPACT_SCALE` | 0.08 | The impact `length` the game scales by 0.08 to the damage value | the game's |  | rules.rs |
| `ENGINE_GATE_LIMIT`, `EMIT_IMPACT` | 11000.0; 500.0 | The engine gate's limit and the impact above which a hit emits, at factor 1 | the game's |  | rules.rs |
| `SPREAD` | f32::from_bits(0x3E4C_CCD0) | the game's | the game's |  | rules.rs |
| `ACTUATOR_THRESHOLD` | 7500.0 | The shift actuator's threshold on our car, for the game's 3000 | guess |  | rules.rs |
| `ZONE_SCALE` | 0.000_5 | The zone scale the constructor sets in every zone | the game's |  | tables.rs |
| `GAME_STEP` | 1.0 / 720.0 | The game's physics step | the game's |  | wheel.rs |
| `TOP_MOUNT_THRESHOLD`, `TOP_MOUNT_MAX_FORCE`, `HUB_THRESHOLD`, `HUB_MAX_TORQUE` | 32_000.0; 70_000.0; 8_000.0; 60_000.0 | NGP's wheel definition's defaults | the game's |  | wheel.rs |
| `STEERING_LOW`, `STEERING_HIGH` | 28_000.0; 60_000.0 | The steering rod's lower and upper force along the axle, N | the game's |  | wheel.rs |
| `ORIGIN`, `REACH` | [0.0, 0.0, 0.35]; 10.0 | The game's probe | the game's |  | zones.rs |

## Water

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `TRACKS` | [0.8, 2.3] | Wheel tracks' distances from the road's edge, m | inferred |  | build.rs |
| `TRACK_WIDTH` | 0.22 | A track's half width, m | guess |  | build.rs |
| `TRACK_WANDER`, `TRACK_WANDER_SCALE` | 0.25; 15.0 | How far a track wanders across the road, m, over this length along it, m | guess |  | build.rs |
| `RUT` | [0.004, 0.030] | Rut depths at wear factor 1, m, inferred from what manuals call usual | inferred |  | build.rs |
| `RUT_HOLLOW`, `RUT_HOLLOW_FROM`, `RUT_HOLLOW_SCALE` | [0.0, 0.05]; [0.4, 0.8]; 2.5 | Hollows along a loose road's wheel tracks at wear factor 1, m deep | guess |  | build.rs |
| `POTHOLE_TARMAC`, `POTHOLE_GRAVEL` | [0.005, 0.03, 0.08]; 0.15 | Candidates kept, tarmac by wear and gravel per unit wear factor | guess |  | build.rs |
| `POTHOLE_RADIUS`, `POTHOLE_DEPTH` | [[0.2, 0.6], [0.25, 0.9]]; [[0.015, 0.040], [0.030, 0.090]] | Radius ranges, m, and depth ranges, m | guess |  | build.rs |
| `UNEVEN`, `UNEVEN_SCALES`, `UNEVEN_WEIGHTS` | [0.004, 0.008]; [6.0, 2.5, 1.0]; [0.5, 0.3, 0.2] | Unevenness at wear factor 1, m | guess |  | build.rs |
| `EDGE_SAG`, `EDGE_SAG_WIDTH` | 0.006; 0.6 | Tarmac's edge sag at wear factor 1, m, over this distance from the edge, m | guess |  | build.rs |
| `BERM` | [0.010, 0.025] | What holds the water at the road's edge, at most, m | guess |  | build.rs |
| `POND_MAX`, `POND_MIN` | [0.06, 0.10]; 0.0005 | The deepest a puddle stands, m, and the least depth kept | guess |  | build.rs |
| `FLOW_EXP` | 1.1 | Freeman's multiple-flow exponent | source | Freeman's 1991 | build.rs |
| `TEXTURE_TARMAC`, `TEXTURE_LOOSE` | [0.0004, 0.0007, 0.0010]; 0.003 | Texture depths, m | guess |  | build.rs |
| `DIP`, `DIP_FROM`, `DIP_SCALE` | 0.007; [0.55, 0.9]; 2.0 | Tarmac's settlement dips at wear factor 1, m deep | guess |  | build.rs |
| `POCKET`, `POCKET_FROM`, `POCKET_SCALE`, `POCKET_WIDTH` | 0.04; [0.5, 0.75]; 3.0; 0.7 | Tarmac's edge pockets at wear factor 1, m deep | guess |  | build.rs |
| `TEXTURE_VARY`, `TEXTURE_PATCH` | 0.3; 25.0 | Tarmac's texture varies by this share either way over patches of `TEXTURE_PATCH` m, so the film over it does | guess |  | build.rs |
| `COLLECT` | [0.5, 30.0] | How much of the routed rain passes a cell, log-scaled from the first to the second drainage length, m | guess |  | build.rs |
| `PATCH_SCALES`, `PATCH_WEIGHTS` | [15.0, 5.0, 1.5]; [0.5, 0.3, 0.2] | The road's patches of wetness | guess |  | build.rs |
| `WET_DRIEST`, `WET_BASE`, `WET_COLLECT`, `WET_NOISE`, `WET_FILM`, `WET_HALO` | 0.3; 0.2; 0.7; 1.0; 0.2e-3; 1.2 | Wet | guess |  | build.rs |
| `DAMP_BASE`, `DAMP_COLLECT`, `DAMP_SHELTER`, `DAMP_NOISE` | 0.0; 1.1; 1.6; 2.4 | Damp | guess |  | build.rs |
| `CROWN_REACH`, `CROWN_COVER`, `CROWN_BELOW`, `SHELTER_GRID` | [10.0, 7.0, 5.0]; 0.25; 6.0; 16.0 | The trees' shelter over the road | guess |  | build.rs |
| `DAMP_POND_LOSS`, `DAMP_POND_SHARE`, `DAMP_POND_MIN` | 0.004; 0.6; 0.001 | Damp | guess |  | build.rs |
| `DAMP_HALO` | 1.5 | Damp | guess |  | build.rs |
| `MANNING` | [0.015, 0.03] | Manning's roughness of the water's flow over the road, s/m^(1/3) | source | Chow 1959 | build.rs |
| `FLOW_OVER` | [1.0, 0.5] | How much of the texture's depth the running water must rise over to count | guess |  | build.rs |
| `WET_RAIN_MM_H` | 6.0 | The rain under `Level::Wet`, mm/h | guess |  | field.rs |

## Ground

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `BAND` | [0.5, 8.0] | The longest and the shortest wave, cycles/m | inferred |  | bumps.rs |
| `LOOSE_FALL`, `HARD_FALL` | 1.46; 2.0 | The fall of the height's power with the wave's number, by surface | source | World Bank TP45; ISO 8608 | bumps.rs |
| `LOOSE_LEVEL` | 0.6 | Loose ground's height over NGP's, set to match the roads of World Bank TP45 | set to match | World Bank TP45. | bumps.rs |
| `SNOWBANK_RESISTANCE` | 0.15 | What a snowbank costs a rolling wheel over road snow's coefficient, per newton of load | guess |  | handle.rs |

## Wheel feel

| Number | Value | What it is | Rests on | Named beside it | In |
| --- | --- | --- | --- | --- | --- |
| `LOW_HZ`, `HIGH_HZ` | 5.0; 30.0 | The band's edges, Hz | guess |  | surface_ffb.rs |
| `LIMIT` | 0.3 | The soft limit, times the car's sensitivity `S` | guess |  | surface_ffb.rs |
| `SUGGESTED_TRAIL` | 0.025 | The mechanical trail, m, set to match AC EVO's torque by front slip angle on the r40 circle | set to match |  | tyre_ffb.rs |
<!-- outcomes:end -->
