# What each tyre type's values rest on

The types are the files beside this one, built into `crates/rerbr-tyre-model` (`catalogue.rs`). The constants every type shares, such as the size law, the load exponents, the pressure and camber terms and the tread's heat path, say what they rest on beside them in that crate.

Grades: **D** is published, or derived from published values by the stated rule. **P** is a proxy, another tyre, road or car. **I** is inferred from drives that did not measure the tyre. **G** is a guess. **NGP** is a curve taken over from NGP's tables by the owner's decision, to go when a published one is found. Names in backticks are entries of `sources/`, and the GT86s' logs of `datasets/`, in `~/rerbr-dev/references/`, which is not in git.

No published force curve of a rally tyre was found, nor a rated load. Almost every level comes from rally cars' telemetry or from road, semi-slick, off-road and truck tyres. `data/tyre-ranges.csv` holds the published range of every tyre on every ground.

## Shape and load

| Key | Value | Rests on | Grade |
| --- | --- | --- | --- |
| `name`, `set`, `kinds` | | The type's name, the set it belongs to (Pro where none is given) and the game's tyre numbers it takes: 0 dry, 1 intermediate and 2 wet on tarmac, 3 dry, 4 damp and 5 wet on gravel, 6 snow | setting |
| `width`, `radius`, `rim_radius` on tarmac | 0.235, 0.3226, 0.2286 m | 235/40R18, a Rally2 car's (`rallystore-pirelli-ra-235-40r18`, `rallystore-pirelli-sottozero-235-40r18`) | D |
| the same on gravel and snow | 0.205, 0.33, 0.1905 m | 205/70R15 of 660 mm (`hoosier-2023-gravel-rally-tyre-sizing`) | D |
| `tread_ratio` | 0.85 | The tread's width over the section's: a tread is narrower than its section | G |
| `reference_load` | 4000 N | Half the rated load, TMeasy's nominal load (`chrono-2023-tmeasy-guess-pars`). Another size scales it by ETRTO's volume law | G |
| `pressure_kpa` on tarmac | 220 dry, 200 wet | The size of the published sets' reference (2.0 to 2.6 bar) | G |
| the same on gravel | 220 | Hot rally gravel tyres run 2.0 to 2.4 bar, from at least 1.6 cold and 1.7 to 1.8 on rough ground (`pirelli-rally-brochure-2023-fr`, `michelin-pressure-2024`) | G |
| the same on snow | 230 | Pirelli's studded tyre goes from 1.6 bar cold to 2.3 hot (`pirelli-rally-brochure-2023-fr`) | G |
| `rolling_over_free` gravel, snow | 0.957 | The maker's rolling circumference over π times the diameter: gravel 0.953 to 0.958, studded 0.950 to 0.961 (`pirelli-ms-rally-catalogue-rallysport-ca`, `bfgoodrich-competition-catalogue-2009`, `michelin-rallye-range-catalogue-2017`) | D |
| the same on tarmac | 0.979, Classic 0.971 | Rally tarmac tyres 0.974 to 0.983 in the same three. Classic takes ETRTO's 3.05 times the diameter for a radial car tyre at 60 km/h. A tyre at 46 % less pressure rolls only 0.9 % shorter, so pressure leaves it alone | D |
| `studded` | snow types | Rally studs. An ice of another friction then adds only what it gives the rubber | setting |

## Grip

`grip` has one row a ground, dry and wet where a ground is both. Every number is the friction, force over load, of a new warm tyre at its reference load: `side`, `brake`, `drive` where it differs from `brake`, and `locked`. A row holds on one material of the game (`Ground::reference`). The ground's other materials scale from it by NGP's friction and by their loose layer (`Ground::layer`). On hard ground a row is where the friction law starts, a few per cent over the peak of a sweep.

| Ground | Rests on | Grade |
| --- | --- | --- |
| `tarmac`, dry tyres, dry | Five semi-slicks on a BMW M2 stop from 100 km/h at a mean 1.27 to 1.37 g (`tyre-reviews-trackday`). The fastest tenth of WRC cars' corners at 60 to 80 km/h reach 1.17 g at the apex in Ypres, 1.40 in Corsica and 1.49 in Spain, downforce included (live telemetry: the speed times the turn of the course at each corner's slowest point) | P |
| the same, wet | `side` keeps 0.77 of dry at 60 km/h: a GT86 on sport road tyres in its own logs, 0.77 under 68 km/h and 0.73 over 90, water not measured (`m3rlin45-gt86-track-logs-2025-26`). `brake`: those semi-slicks stop at 0.54 to 0.66 of dry, and Veith's rough roads bound the loss from below (`veith-1977-trr621`) | P |
| `tarmac`, full wets | Spain 2018 in the rain against 2019's dry passes at the same corners (live telemetry): crews on full wets hold 0.87 to 0.92, the others 0.78 to 0.87. At 49, 69, 98 and 138 km/h the full wets have 1.05, 1.01, 1.10 and 1.19 of the others. One morning, some tyres unknown | I |
| `tarmac`, gravel and snow tyres | Crews on gravel tyres hold 0.79 to 0.86 of tarmac tyres' g on dry tarmac (Spain 2018 and 2019) | I |
| `tarmac`, `locked` | 0.83 of the side peak at 30 degrees, the owner's decision. Rolling tyres keep 0.73 to 0.90 there: Magic Formula sets 0.73 to 0.83, WRC cars in Spain 2021 0.80 to 0.90, a rally car on tarmac 0.71 to 0.83 (`croft-white-2006-cranfield`), locked road tyres 0.73 to 0.82 of their peak (TRL PPR496) | P |
| `gravel` | WRC Finland 2021: slides for `side`, saturated braking for `brake` (`harness/rally_wot.py`), the owner's decision. `locked` is 1.09 of braking on this 15 mm layer and 1.3 on 5 cm of crushed stone (NHTSA DOT HS 808 875). Finland is the grippiest of six dry gravel rallies | I |
| `gravel`, wet | The soft type loses 0.16 and the hard one 0.18: wet ordinary gravel roads hold 0.76 to 0.90 of dry (`gonzalez-2015-trr2473`, `paige-green-1989-gravel-wearing-course`) | P |
| `dirt`, small rocks too | Off-road and road tyres on packed earth (`data/tyre-ranges.csv`). `locked` 1.05: a locked car tyre holds or gains on dry dirt (`cabrera-et-al-2018`, Fig. 7c). A smooth tyre keeps 0.20 to 0.25 of a treaded one's on wet clay (WES 3-703), so tarmac tyres fall that far | P |
| `grass` | Road tyres on grass. On very wet grass a car stops at 0.27 g with ABS and 0.19 locked (SAE 1999-01-1287), so `locked` is 0.7 wet, and 0.9 dry | P |
| `rough` | Between dirt and grass | G |
| `other_hard`: rocks, trunks, poles, an unnamed material | Nothing measured | G |
| `snow`, studded | WRC Sweden 2022 and 2023: corners at 80 to 130 km/h 0.85 g median, 0.91 to 0.92 upper quartile; braking at 60 to 100 km/h 0.71 and 0.75, upper quartile 0.80 (`~/rerbr-dev/hunt-analysis/scripts/snow_places.py`). The upper half is the owner's decision. `drive` is 0.85 of braking, by the crews' starts. `locked` is braking's: 0.93 to 1.00 on packed snow (`ichihara-mizoguchi-1970`). Road studs of 1.1 mm add nothing to a winter tyre on snow (SAE 940092), 20 % in ABS braking on fresh packed snow at -21 °C (Evtykov et al. 2021) | I |
| `snow`, others | Truck and summer tyres on packed snow. Summer tyres hold 0.40 to 0.63 of winter ones | P |
| `ice`, studded | 90 to 100 N a road stud (VTI 966) times the 20 to 25 of a rally tyre in contact, one car's laps of 33.1 s on 7 mm studs against 51.0 on road studs (`hyundai-288-studs-video`), and a WRC engineer who puts it over a gravel tyre on gravel | I |
| `ice`, others | Road tyres without studs hold 0.09 to 0.12 at 0 °C | P |

- `tarmac_damp_adhesion_gain` adds to the grip of a partly wet road on both axes. The full wets take 0.075 at damp, a guess: road tyres corner and brake about the same on a damp road as on a wet one (SWOV R-73-08; ASTM STP 793). Sliding friction leaves it out.
- The dry tarmac and gravel compounds differ in warmth and wear, and the soft gravel one by 2.4 % more on wet gravel and 2 % on wet tarmac. Teams choose soft for rain and cold and find it "too soft" when it stays dry (`toyota-2017-rally-mexico-day-three`). No maker or test gives one compound's grip over another's, so the size is G.

## Stiffness and slide

| Key | Value | Rests on | Grade |
| --- | --- | --- | --- |
| `c_alpha` on hard ground | 24.5 dry tarmac types, 22.9 others | Cornering stiffness over the load, per rad. Between a treaded semi-slick's 21.9 to 22.3 (`megaride-2024`) and slicks' 28 to 32 (`avon-racing-tyre-data-2001-2003`) | G |
| `slide_slip` | 0.3 dry tarmac types, 0.2 others; 0.5 wet | The slip where the side force's fall past the peak sets in. A rolling tyre keeps 0.88 to 0.97 of its peak at 10.5 degrees (SAE 2006-01-3607), a slick 0.89 to 0.94 at 14 (Richardson), a shaved radial 0.67 to 0.79 at 20 (SAE 2006-01-0559), a GT86's track tyres 0.97 at 10 to 20 | P |
| `thin_film_loss` | 0.0050 dry tarmac types | Loss per m/s over 60 km/h on a wet road without puddles. Spain 2018 in the rain, as above: crews without full wets lose 0.0054 from 69 to 138 km/h. The owner's decision | I |
| | 0.0014 full wets | Reimpell and Sponagel's curve for 0.2 mm of water, the owner's decision | D |
| | 0.0037 gravel and snow types | `brush::THIN_FILM_LOSS` | D |

## On loose ground (`loose`)

| Key | Value | Rests on | Grade |
| --- | --- | --- | --- |
| `c_alpha` | gravel 10.2, snow 10.9 per rad | NGP's slope at 15 m/s and 4 kN. Gravel builds its force by the layer's depth instead (`loose.rs`) | NGP |
| `x`, `lateral`, `longitudinal` | | The peak friction at each load, `x` times the reference load, over the one there: NGP's free rolling peak. Every type but the snow ones shares one table | NGP |
| `lateral` at 2.25 and 5 | 0.884, 0.797 | The table's own fall over the lower loads carried on (load to the power 0.87): NGP's own would have the side force itself fall with load, where a soil's strength rises | G |

## Warmth (`thermal`)

The snow types carry none, so their grip stays whole: no maker gives a studded tyre's window.

| Key | Value | Rests on | Grade |
| --- | --- | --- | --- |
| `window_c`, medium tarmac | 50 to 90 °C | Pirelli's P Zero RA table: RA9 20-60, RA7+ 30-70, RA7 50-90, RA5 70-110 (`pirelli-ra-asphalt-pdf`). The medium is the RA7 | D |
| soft tarmac, wet | 20 to 60 | The RA9; Pirelli's rain tyres (`pirelli-rally-2016-ivalto`) | D |
| hard gravel | 50 to 100 | Pirelli's K4 (`pirelli-rally-2016-ivalto`) | D |
| soft gravel | 20 to 60 | Pirelli's K6, the same table | D |
| `reference_c` | 75 medium and hard, 50 soft tarmac, 60 soft gravel, 30 wet | The tread temperature the levels above stand for, where the factor is 1. 75 is a semi-slick's test temperature (`megaride-2024`). The soft ones' lies inside their window, so a warm soft tyre has the medium's grip. A tyre runs about 30 °C on a wet road against 60 on a dry one (`persson-2005-prb`) | G |
| `cold_slope` | 0.005 per °C | Below the window. A passenger tyre gains 0.5 % per °C from cold (`vera-2022-sensors`, Fig. 16), a GT86 on semi-slicks 0.38, 0.2 to 0.7 by corner (`libxrk-toyota-86-fuji-2025`), a GT tyre 1.1, a soft race tyre 0.18 (`west-limebeer-2022`) | G |
| `hot_slope` | 0.003 per °C | Above it. A race tyre loses 0.15 % per °C up to 160 °C (`west-limebeer-2022`), a GT tyre is at 0.85 past its best (`farroni-2020-applsci`) | G |
| `floor` | 0.6 | The least the factor falls to | G |
| `depth` | 8 mm tarmac, 10 mm gravel | FIA rule: grooves of at least 5.5 mm. Makers' new treads: dry tarmac 5.5 to 5.8, wet 5.8 to 6.5, gravel 11 to 12 mm (`michelin-rallye-catalogue-2026`, `versenyabroncs-hankook-rally-weights`). With those the tread runs 1 to 2 °C cooler and the mean grip moves 0.3 % | G |

What the whole gives can be held against: a tarmac tyre going from 1.6 bar cold to 2.0-2.3 hot (`pirelli-ra-asphalt-pdf`), 1.65 to 2.3 on tarmac, 2.2 to 2.6 on muddy gravel and 1.5 to 2.0 on snow (`michelin-rallye-catalogue-2026`). Probes read 90 to 95 °C on gravel (`hoosier-gravel-rally-use-guide-fr`) and 34 to 57 °C after 16 to 20 km at a rally school (`teamoneil-2024-rally-tire-test`), two sources that disagree. Single peaks reach 140 °C on tarmac and 150 °C on gravel.

## Tyre wear

| Key | Value | Rests on | Grade |
| --- | --- | --- | --- |
| `abrasion`, medium tarmac and hard gravel | 0.6e-10 m³/J | Tread worn per joule of slip in the patch, Archard's law as Grosch has it for rubber (`heinz-grosch-2007-rct`). Set to match Hankook's "13 to 14 percent per stage" on Rally Italia Sardegna 2025's gravel (Steven Cho, automotive.messefrankfurt.com), 16 stages of 20.0 km on average, under a person's gravel drives in rally cars with four driven wheels: 7.6 to 8.9 MJ a tyre per 20 km. "Percent" is read as the share of the tread's depth | set to match |
| the same, soft and wet types | 0.9e-10 | 1.5 times as fast. Teams and makers say soft tyres wear faster (`toyota-2017-rally-mexico-day-three`), none by how much | G |

- One value serves every ground. Pirelli and Michelin rate roads smooth, medium or abrasive for the choice of compound and give no figure (`pirelli-ra-asphalt-pdf`, `michelin-pspro-rally-sheet`).
- A worn tread's dry grip falls (`tread::wear_grip`) and its stiffness stays. With 60 % of its tread gone a summer road tyre is 30 % stiffer and grips 10 % more (`singh-sivaramakrishnan-2023-goodyear`), and a touring car's slick stiffens 6 % per 0.75 mm (`chalmers-richardson-2017`). No rally tyre is measured.
- Not found: wear on a tarmac stage, a rally tyre's measured abrasion, a tread measured after a stage.

## The Classic set

The tyres of the 1970s and 80s, the owner's decision. Each `classic-*` file is a Pro type (`rally-tarmac-dry`, `rally-tarmac-wet`, `rally-gravel-hard`, `rally-snow`) with these changes. One compound serves a surface, dry or damp. No rally tyre of the period has a published grip test.

| Key | Value | Rests on | Grade |
| --- | --- | --- | --- |
| `side`, `brake` | 0.85 of Pro on tarmac | Five semi-slicks stop at 1.11 g in 2005 (`autobild-testtuning-2005-semislicks`), five at 1.30 on another car in 2026 (`tyre-reviews-trackday`). At 4 to 8 degrees of slip the front axle of a 1960s Corvette race car holds 1.02 to 1.07 of this type's grip and a Ferrari 250 LM's 0.80 to 0.88 (Stanford's Revs logs, `harness/revs_replay.py`), their tyres unnamed | P |
| | 0.90 wet and gravel, 0.95 snow | The owner's estimate, smaller where blocks and studs do the work. The hard rows' `side` is set so the peak, not the row, holds the share | G |
| `locked` on tarmac | 0.864 of `brake` | A gentler loss past the peak (Pro 0.83 to 0.85) | G |
| `slide_slip` | 0.3, wet 0.75 | A later fall: bias tyres hold their peak to about 30 degrees (`bergman-1977-trr621`) | G |
| `c_alpha` | 0.78 of Pro, both | A cross-ply's typical 0.12 per degree over a radial's 0.16 is 0.75 (FME Transactions 41/1, an extract); rally tyres turned radial in the period | P |
| `window_c`, `reference_c` | 35 to 80, 60 °C on tarmac and gravel | One compound for cool and warm roads, whole from the 35 °C a stage may start at | G |
