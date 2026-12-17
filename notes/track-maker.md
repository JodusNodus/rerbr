# Track maker

Real-world stages as BTB stages from open data (LiDAR, PICC, OSM, orthophotos), baked and refined by hand or agent, not
procedural. Personal use: built stages are not distributed. Crate `crates/rbr-track-maker`, a third front end on `rbr-btb-writer`
beside `rbr-ac-tracks` and `rbr-dirt-rally`. First stage: Spa Rally 2024 SS13/SS15 Chevron (`TM_chevron`, local folder
`~/rerbr-tracks/spa-chevron`). Distances are the full stage's driveline `s` (`driveline.ini` index x 2.5; the driveline starts 50
m before the start line, stage d = s - 50) unless marked "route m": the cleaned route polyline's metres fall short of s (21 m at
6800, 45 m at 13400), so hand lists in route m go through `cli::route_to_arc`.

## Rules and preferences

- Quality and brightness bar: AC Crequy 2025 (`AC_crequy_2025`, northern France, the Ardennes' feel) under `--clouds heavy`. The
  onboard video decides content only (what stands where, species, season, heights). Never darken to match the video: its camera
  exposes for the sky, and the video-matched grades read near black under our lighting.
- The goal is the feel (user, 2026-11-30): close to the video in vibe and important scenery: the road's surface, the
  vegetation's character and season, the buildings, the lie of the land. Exact placement (one tree, one bush) is not the goal,
  and no numeric score is a target. `video-match.py pair` is for seeing the same view side by side; its region numbers are
  diagnostics, never something to optimise.
- Local only, never committed: stage folders (`RBR_TRACKS`), sources, bakes, edits, hand lists, tree-set manifests, the video and
  everything read from it, every asset (`~/rerbr-tracks/assets/<source>/...`, each folder with `SOURCE.json`).
- Assets in a stage: CC0 or CC-BY only (Poly Haven, ambientCG, allowlisted Sketchfab, public-domain sign faces), no game or
  community assets. CC-BY lines from each folder's `license.txt` go to the track.ini comment and `tm-build.json` (`tree_credit`,
  `prop_credits`).
- Credits: "Service public de Wallonie (SPW) - <dataset> (<date>)", "© OpenStreetMap contributors" (ODbL: share-alike only if
  derived data is distributed), Mapterhorn, PICC as `survey_credit`.
- Every option is opt-in or has an `off`; absent, the build is byte-identical (`same-build.py`). Shared writer code keeps the
  Assetto and DiRT outputs unchanged (a unit test pins the FNV-1a of `trees::write`'s output).
- Drawn-only changes keep driveline, pacenotes, spawn, track.ini, mat.ini surface ids, collision triangles and collision objects
  (CRC multiset) identical: `proof.py BASE NEW` on pieces built from the base commit. Collision changes also need the probe and an
  autopilot drive.
- Calibrate looks on full pieces with every model in view: the renderer's exposure follows the view, so a ground-only build or a
  change to one class moves the others.

## Decisions (2026-11-26)

- Name `rbr-track-maker`; projects live in `RBR_TRACKS` (set in `dev.env`), never in git.
- Shared assembly: `rbr_btb_writer::assembly` holds the mesh `Builder`, `Course` (kept stretch, origin), `snap_to_ground`,
  `collision_meshes`. DiRT uses all of them; AC uses the last two and keeps its own builder (tied to its tile
  bakes) and course setup (keeps the source arc, no ring closing). Evidence: DiRT Hell rallycross and Ghymno 01 route 0, AC Glava
  Zete (plain and `--remesh`) and Bremgarten `--circuit` byte-identical before and after.
- A Python step is allowed for classifiers. It only writes masks into the bake; the Rust build reads masks and runs no ML.
- Network fetching sits behind a feature or binary: the core crate has no network dependency.

## Generator or stage data (2026-11-30, user)

Every change decides where it belongs. Generator (code, rules, parameters): the fix would be right on another Spa stage
unattended, follows from data available everywhere (LiDAR, PICC, OSM, ortho) and is measured over many spots (woods verge
strip, hedgerow shapes, litter near roads). Stage data (the stage's edits and bake files, each entry with a reason and its
evidence): the input data is wrong or missing at that place (survey older than the video, a LiDAR clearing where the
video has a wood) or a one-off fact only the video shows. No place special cases in code (no s ranges or coordinates).
Grey zone: a general hook in the generator, the stage supplies the data. A kind of stage edit that keeps recurring is a
candidate for a generator rule that detects it.

## Sources (verified 2026-11-26, Chevron)

- Stage: SS13/SS15 Chevron, 13.67 km, Chevron's square through Chession, the Lienne valley and Rahier to the Xhierfomont hairpins
  (lon 5.72-5.79, lat 50.37-50.42; the 2025 edition is another route). Route: the 2024 line from rally-maps' Leaflet map
  (DevTools, `L.Polyline.toGeoJSON`), in `sources/` only (rally-maps refuses automated fetches; its data is theirs); 13 597 m,
  within 0.6 m of OSM roads (median), heights 191-361 m, steepest 16.9 % up, 14.2 % down.
- Terrain: SPW "Relief de la Wallonie - MNT 2021-2022", 0.5 m, CC BY 4.0, via Mapterhorn (source `bewallonie`) as Terrarium WebP
  PMTiles with range requests: `https://download.mapterhorn.com/6-33-21.pmtiles` (z13-18; west of 5.625 E `6-32-21.pmtiles`).
- Point cloud: SPW "Nuage de points LIDAR 2021-2022", LAZ, EPSG:3812, 6.8 pts/m², 500 m tiles, CC BY 4.0. Classes 0 unclassified
  (cars, fences, wire, low scrub), 1 off-ground/buildings, 2 ground, 4 high vegetation (from about 2 m), 9 water, 10 bridge, 15
  power line; no 3 or 5. Only as province zips (Liège 222.5 GB, no Range) or the geoportal's custom download (by hand, emailed
  within 48 h). `scripts/lidar-fetch.py` streams the Liège zip once and keeps the tiles within a buffer of the routes (15 MB/s,
  stops when it has them; Chevron's came after 65 GB) in a shared store (`~/rerbr-tracks/lidar-liege`), `link` puts a stage's
  tiles (1 km of its route) in its `sources/lidar`. Its URL is a geoportal download result (`RBR_LIDAR_ZIP` overrides).
- Orthophotos: SPW "Orthophotos 2023 Été", 25 cm, May-June 2023, CC BY 4.0, `IMAGERIE/ORTHO_2023_ETE/MapServer/export` (bboxSR
  4326, imageSR 3812, at most 4096 px, PNG24, ~1.4 s an image; Wallonia only). The "dernière campagne" service is under SPW's
  web-service terms, not CC BY. Summer and sunlit: shade is blue-green, fields straw, shoulders pale.
- PICC: SPW, CC BY 4.0, anonymous, `geoservices.wallonie.be/arcgis/rest/services/TOPOGRAPHIE/PICC_VDIFF/MapServer` (polyline + 300
  m buffer, `outSR=3812`, 2000 a page; `picc-fetch.py ROUTE OUTDIR` saves `layer-<id>.json`, `picc::read` parses it). Used: `POT`
  poles, `PYL` pylon, `CTR` fences (they run inside hedges), `MUA` walls, `AIS` isolated trees (field trees, not hedge-row ones),
  `HAI` hedges, `RAB` tree rows, `TAH`/`TAB`/`FOB` bank lines (no height; poor match to the video's banks), layer 11 buildings,
  `SEC` rails, layer 20 `VOB` road edges (not `BVT`). No reprojection: the PICC pylon is 0.8 m from the LiDAR's, 95 of 111 LiDAR
  poles have a PICC pole within 1 m. PICC has 74 fence runs (11.7 km) where the video hand list has 15.
- OSM (Overpass: `osm::OVERPASS` tries the main server, then the mail.ru and kumi mirrors in turn, `RBR_OVERPASS` first when set; User-Agent `rerbr-track-maker`): 6 of ~309 public-road ways carry
  `width`, half lack `surface`; few barriers, no street lamps.
- Leaf type not fetched: Copernicus HRL DLT 2018 / `FTY` needs a CDSE account (download 401, eodata S3 403).
- Data years against the video (Nov 2024 onboard): LiDAR and MNT 2021-2022, flown leaf-off (lane hedges read 1.2-1.7 m where the
  video's are 3-5 m); PICC mostly surveyed 2015-2017 (`DATE_LEVE` 2015/2016/2023 on 17 % of features, `DATE_MODIF` bulk 2021);
  ortho summer 2023; OSM current. Where they disagree with the video, the video wins (stage data).

## Stage folder and commands

A stage is a folder with `stage.json`: name (`TM_...`), title, route file, from/to km, optional inputs (bake files, LiDAR and PICC
folders, video alignment, `tree_set`, `packs`, edits) and build `options`, all relative to the folder
(`scripts/track-maker/stage.example.json` documents it). Layout: `sources/`, `bake/` (regenerable route, trees, poles, hand lists,
road look, edits), `overrides/` (planned: hand edits of bake files), `out/` (`stage::publish`), `logs/`, `segments/` (piece
sheets). Same sources and bake files always give the same stage; agents edit bake and edits files, never the output.

- `scripts/track-maker/stage.py` turns `stage.json` into the `build` flags (one source for `stage-build.sh` and `segment.sh`); an
  optional input whose file is missing is left out. Asset defaults from `RBR_POLYHAVEN`, `RBR_WOODS_DETAIL`, `RBR_GROUND_CLASS`,
  `RBR_SURF_GROUND`, `RBR_SURF_WOODS`, `RBR_PROPS_INDEX`.
- `stage-new.sh [--dry] [--like OTHER] DIR ROUTE.geojson FROM TO TM_NAME`: layout, `stage.json` (`--like`: OTHER's options and
  packs, no bake files or edits), the cache's osm/ortho/dem/trees as links into `RBR_SHARED_CACHE` (they are keyed by map
  square or model: stages on the same roads fetch once), `picc-fetch.py`, `lidar-fetch.py link`, then `trees` and
  `poles --picc`; prints what is left by hand. Chevron's `trees` file is a
  chain of variants (understorey, hedges) of the raw output, not reproduced by the script.
- `stage-build.sh DIR [--piece FROM TO --name TM_piece] [--print] [flags]`: rebuilds the release binary, builds the stage or a
  piece (with `--full-stage` when the full stage is installed), logs to `DIR/logs/`; `RBR_SCOPE` is a command prefix (memory cap).
- `segment.sh FROM_KM TO_KM [EDITS...] [--label L --step M --at "M..." --name STAGE --no-lidar --preview]`: piece build (default
  `TM_seg`; `--name` for parallel workers), alignment shifted by `where --alignment`, `video-compare.py` sheets named by full s
  (`dNNNNN.png`), with `.json` (camera, lens, projected shapes) and `-labels.png` (buildings `osm N`/`lidar N`/`added N`, edits
  entries, trees within 60 m). `RBR_STAGE_DIR` picks the folder, `RBR_BUILD_ARGS` adds flags, `RBR_VC_ARGS` camera args (`--height
  7 --pitch -88` top-down); `--preview` drops `--far-trees` and `--bank-props`. 0.4 km: 43 s open, 89 s woods (warm).
- `rbr-track-maker build --route R --from KM --to KM --cache DIR [flags]`: progress lines start `[ total s +step s]`
  (`timing.rs`); `tm-build.json` holds sources, counts, credits, `s_offset`, `edits`.
- Subcommands: `trees --route R --from KM --to KM --lidar DIR --out F.json [--shrub-reach M]` (40, 0 none); `poles ... --lidar DIR
  --out F.json [--picc DIR] [--picc-bare M]`; `picc --picc DIR --out F [--route R --to KM]` (bake JSON, `fence_runs` in `--fences`
  form); `osm-check`; `props-index --assets DIR --out DIR/props-index.json`; `labels` (`labels::project`; `label-sheet.py` draws).
- `where --stage DIR [--route F] (--s M | --route-m M) [--lateral L] [--json]`: e, n, z, heading and route metre (`hand lists` /
  `list_m`) of a full-stage s (L + right; a piece adds its `s_offset`). `where --alignment IN --out OUT --shift M` rewrites
  alignment.json (video second to route m) as full s minus the shift. Both directions take the nearest point of the other
  line, as the build's `cli::route_to_arc` (an earlier window s-80..s+30 clamped where route m ran over 30 m ahead of s, Spa 2026
  Chevron 8-14.4 km and Theux past 7.5 km, folding at hairpins, so lists written with it drew up to ~100 m early). No metre past
  30 m off.
- `locate --stage DIR --lidar DIR (--s M | --d M | --t SEC --alignment FILE) (--pixel X,Y | --map E,N[,Z]) [--what --objects FILE]
  [--height] [--yaw]`: the video camera (1.3 m up, 16.5° up, HFOV 100, 1280x720) ray-marched over a 0.5 m grid of the highest
  LiDAR return (not power lines; no LiDAR: the road plane); `--what` names the building prism or tree hit. Linear lens, grazing
  rays give no range; lens and ray are good to 1-2 m, the alignment is the bigger error (10-15 m at landmark checks).
- Scripts are in `scripts/track-maker/` (video ones in `scripts/`). Checks: `python3 -I scripts/track-maker/same-build.py BASE
  NEW` (files byte for byte, zip members by name, size and CRC, `tm-build.json` as JSON); `proof.py BASE NEW` (local, not in git:
  physics files and collision). Probe: `rbr-ac-tracks prepare` then `probe` (wheel tracks ±0.75 m; `RBR_PROBE_XSECTION`,
  `RBR_PROBE_STEPS`, `RBR_PROBE_CELLS`, `RBR_PROBE_PROFILE`). Autopilot: headless `--btb 41
  --surface tarmac --car 2 --top-speed 25`.
- Frame cost: `viewer STAGE/track-1_M --camera ... --size 1920x1080 --fov 100 --no-hud --no-sound --frames 60 --profile
  --screenshot X.png` (GPU timestamps, CPU encode, `FrameStats`; runs agree within 1 %).
- Examples `roadtex`, `roadvariants`, `grip_report` (`dump`, `across`), `atlassheet`, `shrubsheet`, `crownsheet`;
  scripts `luma-classes.py` (class means: sky, road, verge, field, crowns, foliage, walls, hills, roofs),
  `sweep-score.py`, `lift-tree-set.py`, `desat-tree-set.py`, `grade-lut.py`.
- Viewer gotchas: `--enhance all` leaves out `grass` (`all,grass` draws it); `--clouds`/`--sky` act only under `--enhance`;
  `--serve` `goto` did not move the headless camera (unverified why).

### Build flags

| Flag (stage option) | Default | What |
| --- | --- | --- |
| `--lidar DIR` | none | Enables paved width, verge cut, bridge refine, rock, `osm+lidar` buildings |
| `--ortho on\|off` | on | Orthophoto ground |
| `--near-res M` | 0.5 | Near ortho m/px (0.25 native: +50 MB, barely crisper) |
| `--vista M` | 10 000 | Far ring end (the renderer's far plane is 10 km, `coords::FAR`) |
| `--paved-width lidar\|off` (`--paved-dump`) | lidar with `--lidar` | Paved strip from LiDAR intensity |
| `--road-source picc` (`road_source`) | LiDAR | PICC-primary road fit |
| `--road-line paved\|fit` (`road_line`) | paved with PICC | Line on the paved strip's middle (`centre`), or the bench fit's |
| `--osm-roads guide\|paved\|sideroads\|off` | off | OSM assist for strips and mouths; side roads |
| `--road-texture DIR`, `--road-look FILE` | flat grey | Road diffuse and look |
| `--road-rough IRI\|off`, `--road-edge off` | 1.0, on | Roughness field; raised edge |
| `--gutters FILE`, `--guardrails FILE`, `--fences FILE` | none | Hand lists (route m) |
| `--props osm\|FILE`, `--props-index FILE`, `--sign-faces DIR` | none | Props, model library, sign faces |
| `--edits FILE\|DIR` (repeatable) | none | Stage edits |
| `--trees F --tree-models DIR`, `--tree-set FILE` (`tree_set`) | none | Trees; manifest |
| `--near-detail`, `--near-mesh` (`near_mesh`) | off | Detailed voxel near models; banded meshes |
| `--understorey off` | on | Build-time understorey seeding |
| `--hedge-sections DIR` (`hedge_sections`) | off | Hedge rows as sections |
| `--far-trees` (`far_trees`) | off | Far woods and tree lines |
| `--poles F` | none | Poles, pylon, wires |
| `--buildings osm\|osm+lidar`, `--building-reach M`, `--building-detail` | none, 200 m, off | Buildings; facade detail |
| `--barriers osm\|osm+picc [--picc DIR]` | none | Walls, fences, hedges, rails |
| `--yards osm\|off` | off | Loose surface ids on tracks, drives, farmyards |
| `--verge-grass on\|off\|tufts` (`verge_grass`), `--tuft-cards DIR` (`tuft_cards`) | on | Verge tufts and strips |
| `--verge-cut off` | on with `--lidar` | Ditches from LiDAR ground |
| `--rock on\|off`, `--rock-bare A-B,...`, `--rock-dump FILE` | on with `--lidar` | Rock faces |
| `--ground-detail DIR`, `--woods-detail DIR` | none | Detail layers (also building photos) |
| `--surf-ground DIR`, `--surf-woods DIR` | none | Photo slot packs |
| `--ground-class DIR` (`ground_class`) | off | Land classes (needs `ground_detail`) |
| `--ground-material BAND,TINT` (`ground_material`) | off | Near ground as height-blended materials |
| `--grass-fx` (`grass_fx`, `""` for defaults) | off | GPU grass cover map and atlas |
| `--bank-props` (`bank_props`) | off | Roots, stones, sticks, logs on woods banks |
| `--air-saturation/-exposure/-sun-tint/-grade` (`air`) | none | `[ReRbrAir]` keys |
| `--objects FILE` | none | Dump of every placed object |
| `--full-stage DIR` | none | A piece reads hand lists as the full build does |

## Pipeline and first milestone

Fetch, route, profile fit, remesh, ground and cover, trees and buildings, write (`driveline_ini`, `pacenotes::notes_with`,
`spawn_ini`, `write_provenance`), check. `geo` matches SPW's GeometryServer to 1 mm; `pmtiles` reads v3 by byte range; `dem`
caches `<cache>/dem/<z>/<x>/<y>.webp`. Milestone exit: driveline within ~0.5 m of the real road centre, no vertical-acceleration
spikes on smooth tarmac, a crest, a junction and a fast kink right against the footage (`stage-sweep.sh`).

## Route and road fit

- `route::clean` drops the rally-maps line's repeats and reversals (1.6-3.3 m doubling back at five places in km 7.8-8.8); not the
  cause of the rough road.
- `profile` (bench fit): every 2 m, samples ±10 m at 0.25 m, takes the flat run (cross-slope ≤ 0.12 over 1 m, 2.5-9 m wide)
  nearest the tracked offset, smooths (median of 5, Gaussian 6 m) and moves the line onto it. Held within 0.75 of a bend's radius
  on its inside (else a 178° fold at 1.7 km), the road's middle within 4.5 m of the route, the tracked offset returning 0.5 m a
  station when none is found, gaps over 10 m taking the route (else a junction led it 8 m off for 160 m). Found at 98 %; widths
  3.1-9.0 m (9 is the cap: junctions, apexes).
- `route::limit_curvature` (`profile::TIGHTEST` 5 m, `KEEP` 2 m): relaxes bends tighter than 5 m but moves no point over KEEP from
  the fitted line (uncapped it cut 4-7 m through the trees at the 2.64 km junction; that kink stays).
- `profile::level` (after the bridges): keeps the terrain's height on the line and takes, at offset d, the Gaussian average (sigma
  8 m) along the line of terrain(d) minus terrain(line), within half width + 2 m, fading over 2 m more. Cause: the terrain's
  cross-slope wobbles a few mm a metre and each twisted quad folds along its diagonal (crease pairs every 1.2-1.5 m). It takes ~15
  % off crossfall that changes within 16 m; built road against LiDAR |dz| median 2.3 cm (the cloud's own noise). Did not work: a
  smoothed strip (sigma 2-8 m, line or quadratic fit), a smoothed line height, a smoothed profile alone.
- Straight across (`profile::level`, `CORE` 1 m, `CROWN` 8 % to `LANE` 1.5 m, `BANK` 1.5 m): across its width the road is a straight
  line at the crossfall of its middle 2 m plus the terrain's own shape, soft-limited (tanh) to 8 cm a metre from the line out to
  1.5 m, so 12 cm at most at any width: small shapes pass as surveyed, a bank does not. The ground returns to the terrain's over
  1.5 m past the edge. The limit is the narrow stations' own shape (to 3.2 m wide: median 5 cm a metre, a tenth over 10); 2.5 cm
  a metre flattened those (the user: "some non flat shape is perfect and normal and expected"). Why: where the fitted width
  reached past the real shelf (widening at apexes and junctions, up to the 9 m cap) the edges took the bank's or the fill's
  height and the road was a dish (the user, 4 Dec 2026: "very concave on side of tight hilly points", Theux most); Street View
  (Theux route 2045 m) shows a flat lane cut into the slope, bank up one side, fill down the other. `build --section-dump FILE`
  writes width, crossfall and each edge's height over that line every 2 m and stops. The crossfall stays the terrain's (to 24 %
  in the S-bend at route 3.94-4.00 km, banked on the onboard; no Street View there).
- A road's cut bank (`detail::CUT_BANK`, 3 to 8 m from the paved edge): the face `BANK` leaves at the road's edge is 40 degrees and
  more, and the slope's own rules drew it as rock in brown teeth (`rock_share` is the face's: the two halves of a cell
  either side of 30 degrees) and thinned its grass to a bare flat. Street View's banks there are grass (Theux route 1840,
  2045 m). Within 3 m of the edge the slope alone calls no rock (`detail::slope_rock`; the survey's rock faces stay)
  and does not thin the grass (`build`'s cover), both in full from 8 m.
- Bridge openings (`build.rs` `open`) look up the two grounds only inside each `Bridge::bounds` grown by `profile::reach`
  (the levelling's read radius); elsewhere they agree bit for bit. Pieces over both bridges are byte-identical; the unlimited lookup cost 312 s of a full build.
- `keep_under_band` (`build.rs`): on a narrow shelf (km 11.6-11.9) ground faces kept across the band's edge rose 1-2 cm over it;
  their unsettled corners are lowered until none of 91 test points is above the band. A corner comes down by the most any face
  needs, in every face on it (lowering per face cracked the ground along the edge).
- Paved width (`paved`): asphalt is darker than grass in class-2 intensity (800-950 against 1100-1250). Per 2 m station: returns 3
  m along x 8 m across, median per 0.75 m window every 0.25 m, asphalt level the 25th percentile within 2.5 m of the line, verge
  the 85th, threshold half way, contrast ≥ 180; the strip is the darker run holding or nearest the line, 1.5-9 m; found at 81 %
  (canopy elsewhere). The strip's middle is not the bench's (-2.0/+1.3 m p10/p90), so ribbon and road collision centre on it
  (`build::Paved`), at least 2.4 m wide (`NARROWEST_ROAD`; the PICC-primary fit's strip at least 2.2 m, `roadfit::NARROWEST`) and 1 m
  either side of the driveline: Street View looking down puts Theux's farm lanes at 2.0-2.1 m (s1300, s1875, s8475; the photo 2.0 m
  at s9300-9350), and higher floors raised a third of Theux's stations. `paved::extents` smooths width (median 31, sigma 15 m)
  and middle (median 21, sigma 8 m) apart; `paved::trim_bulges` pulls an edge to the 200 m running median where a station is
  over 1 m wider; `paved::wobble` is logged. The driveline's own jitter limits edge straightness.
- Lanes inside PICC's pair (`paved::lanes_inside`, the paved pass only; the line pass keeps the pair): off the look's
  centre-marked stretches, where the pair is under `LANE_WIDEST` 6 m, the strip is the pair less `LANE_MARGIN` 0.15 m (only on
  a stage whose look paints centre lines at all; the build logs `lane widths`). Road check stations: PICC is 0.48 m wider than
  Street View looking down but 0.06-0.16 wider than the photo (its widths are whole 0.25 m pixels); margins 0.10-0.15 put the
  most stations within 0.2 m of the footage (67 of 141), 0.3 m and more put 7-34 stations 0.3 m further off; the LiDAR intensity
  edge as the inner bound did worse. Plan of the driveline unchanged; its height moves up to 4.5 cm (the road's levelling follows
  the paved width).
- Hand widths (the road look's `widths`, `from`/`to` route metres, `width` m clamped 1.8-12): the paved width over the stretch
  about the fit's middle, eased over `paved::EASE` 10 m beyond each end, no floor or cap (`paved::hand_widths`, after the
  extents). For a place where the survey and the fit disagree with the video (Chevron 2900-3000: Street View looking down
  4.15-4.44 m at s2925, the fit 5.0 m).
  A hand width is the asphalt's: over gutters the paved width is the entry plus the strips' insets (Street View measures
  between the pale strips, Chevron s2800, s3300; PICC's edge holds them, PICC - SV about 1.0 m there).
- OSM assist (`--osm-roads guide`): a strip over 2.5 m from the mapped way is dropped and a missing one takes the way's centre at
  the median width; across a side road's mouth each edge is held to the line of the edges before and after (+0.4 m). OSM follows
  the asphalt better than the bench (0.32 against 0.62 m median) but the line is never moved onto it (off the road at 2.64, 8.81,
  12.7 km).
- PICC-primary fit (`roadfit.rs`, `--road-source picc`, opt-in): a 2 m dynamic path on `VOB` edge pairs (95.3 % of stations,
  longest gap 74 m), LiDAR, canopy-aware ortho, OSM and smoothness in the gaps; `paved::extents_fitted` keeps surveyed edges. Edge
  error p50/p90 0.16/0.76 m (the bench's 0.39/1.23), width bias +0.01 m (+0.27); full build valid (fullest cell 64 515 of 65 536). Not
  default: the driveline leaves the strip at 20.8 % of stations in km 3.5-4.2 (2.33 m max); recentre jointly before switching.
- Road line on the strip (`centre::line`, `--road-line paved`, default with `--road-source picc`): the bench fit took verges,
  drives and yards (its middle over 1 m off PICC's centre at 30 % of stations) and kept 20-160 m swings: S-bends of 1-2 m over
  40-60 m on straights (37 sections over 0.4 m rms; driveline wiggle against PICC 0.57 m rms, OSM's 0.19). The line moves onto a
  first PICC-primary pass's strip middles and is smoothed by a third-difference penalty (Whittaker, lambda 200 on 2 m stations:
  straights and arcs free, so bends keep their radius); surveyed stations weigh 1, unsurveyed ones within 40 m of a survey
  nothing (bridged: junction mouths), deeper ones up to 0.1; then `limit_curvature`. Pieces: wiggle 1.44 -> 0.02 m rms at
  0.85-1.25 km, hairpin exit at 7.9 km on the road (3.1 m inside before); the line is 0.5 % shorter there.
  Changes the driveline, road collision and pacenotes.
- A published line far off the road (`RoadEdges::onto_survey`, with `--road-source picc`, before the fit): where the route lies
  over 5 m beside the PICC road's middle the build's line is moved onto it (2 m stations, the neighbouring edge pair nearest
  the station before's within 30 m, no jump of 6 m or more to a middle 3 m or more off; median 30 m, sigma 15 m, ramp from
  60 m before). The fits reach 8-9 m: Chevron's route runs +11.0 m beside the N-road at 9362-9678 and -11.2 m at 9846-10474,
  where the fit drew a 3 m strip under the bank and left the driveline on the bank (now 6.7 m, p10 6.2, as PICC's). Route
  metres stay the published line's (`route_to_arc` projects), the moved line starts from the whole route so a piece gets the
  stage's. Other Spa routes have such stretches: Theux -12.2 m at 3986 and -7.1 at 1676, Wanne +6.6 at 7734, Spa -8.1 at 5824
  and -6.1 at 3548 and 9816.
  An unpaved lane: the survey holds no forest lane, so along the road look's unpaved stretches a station without a
  surveyed pair takes the crossing of OSM's unpaved ways (`osmroads::unpaved`: a loose `surface`, or a `track` not grade 1;
  no paths) as the middle, and the line moves from 1.5 m off it (`LANE_FROM`). Theux's route (vertices 110-164 m apart in
  the forest) ran up to 11.5 m beside its lane at 346-1268, through the trees, and the lane drew as a parallel gravel
  track strip with its trees dropped; now moved at 302-824 (-11.2 m), 874-1312 (-13.5 m), 2444-2798 (+4.5 m), 2858-3024 (+5.4 m).
- Route ends: the stage keeps 50 m of road before `from` and 40 m after `to` (`Course::new`), or `build --margin M`
  (stage.json `margin`, the full stage only; `trees` and `poles` take it too) M at both ends, as far as the route goes: 200
  (user, 3 Dec) hides the road's ends from the start line and past the finish. A published line runs start to finish
  exactly: `scripts/track-maker/route-extend.py ROUTE OUT [--before 60 --after 60]` continues both ends along the OSM way
  they lie on (straightest at junctions, no paths, no turn over 110°). Spa 2026: `--before 210 --after 210` (210.0-210.3 m
  added at all eight ends, `bake/route-extended.geojson`), `from` 0.21, `to` the extended length less 0.21, `margin` 200.
  A stage without `margin` keeps its driveline s (TM_chevron's sheets and lists are in it).
- Start and finish are route metres like the hand lists (`--from`/`--to` through `route_to_arc`), not the line's arcs `from - lo`,
  `to - lo`, which drift from the route where the line is longer or shorter (Chevron: the fit 13655 m, the centred line 13546 m,
  the route 13608 m). Chevron's finish is the route's last metre, rally-maps' finish point (13.608 km): the onboard's chequered
  flag icon (1011 s) appears where the road leaves the open field into the wood at the forest track's mouth with its round
  no-entry sign (OSM way 44028118 node 20, tracks 153658417 and 1416913854). `bake/route-extended.geojson` (stage data) adds
  153 m of that OSM way for the run-out.
- Bridges: the terrain is bare earth, so a bridge is a dip. `bridge::find` raises dips over 2 m under a chord ≤ 30 m to the chord
  (width + 0.5 m, 1:1 sides); `bridge::refine` takes extent, height and width from class 10 (12+ returns a metre): 2.7 km deck 33
  m, 9.4 km 31 m (OSM ways 916773019, 342138355); ends rise at 3 %. `deck`: ground opened to the bare valley, slab 0.6 m, parapets
  0.9 m (the video's estimate) x 0.35 m colliding on the ground id; the slab top (`deck::is_slab_top`) is drawn with the near
  ground (it read white). The parapets' stone is a roadside wall's tone (`DECK_COLOUR` 0.20; at 0.42 they drew white, Street
  View's are dark stone and green railings, Chevron route 12390). No water (a footprint patch ends abruptly). Culverts under 2 m
  are driven as dips.

## Ground mesh and collision

- Ground: 1 m cells within 15 m of the line (1 m to 60 m put 63 k corners in the hairpins' cell), 4 m beyond; collision to 60 m,
  and 1 m cells within `WAY_FINE` 3.5 m of every side road's and track's strip inside that reach (on 4 m cells the side road's
  bed and the banks beside it folded into facets: Theux 1866 m, 14-20 m out, the junction's 1 m roughness rms 12.6 -> 8.5 cm,
  collision +9 % on the piece);
  drawn to 150 m; coarse cells are fans on the fine lattice; faces the band touches settle onto it. Vista 150 m-3 km from z13 in
  16-32 m cells; far ring 2.85 km to `--vista` in 80 m cells, 2048 m tiles, `LODOut` 12 000, no shadows, starting 150 m inside the
  vista 12 m under and rising over 200 m. Curvature d²/2R from the nearest line point. No haze in the stage (`mist=0`).
- The road is its own ribbon (7 columns with `pavement`) 2 cm over the collision band; each pair of columns lifts by the most the
  surface rises over their chord at 5 probes (≤ 0.1 m; else a ground stripe showed through).
- Cells: BTB collision cells come from a kd-tree over all collision faces (`rbr_btb::col`), so splitting meshes cannot help. A
  cell counts 3 vertices a face up to 21 845 faces, then each distinct corner once; the build fails only over 65 536 distinct
  corners (~130 k faces), so "fullest cell 65 457" is 21 819 faces, not a near miss. The split is chaotic: small changes move it
  by thousands.
- `build::SPLIT` 0.05: 1 m cells within 11 m split into four where the ground's edge middles or centre lie over 5 cm off (edges
  shared with unsplit cells stay straight); 0.07 saved 7 % but filled one cell more. A stage with more ditches may need more.
- `cracks::fill`: split edge middles settled onto the band left T-junction cracks (2-23 cm, sky through edge-on) beside straight
  neighbour edges; vertical drawn-only fillers close them. Collision unchanged.
- Verge cut (`ditch.rs`): class-2 returns 0-7 m past the paved edge in 1 m x 0.25 m bins (median, ≥ 2) over `bare` less the
  stretch's datum; zero on the strip and 0.7 m past it (from 0.25 m, ground faces lay under the wheel tracks), held to 5 m, faded
  to 7 m, zero in empty bins, near stubs and under decks; added to `ground` and `bare`. `ditch::despike`: a bin over 0.25 m above
  the median of ±4 stations takes it (shrubs read as ground made 1 m mounds). +40 % collision; 10-20 cm ditches are not reached.
- Whole stage: creases p99 1.14/1.10°, steps over 2 mm 1/km (on 25 % grade breaks the chord fit's step is about twice the
  tolerance; accepted), autopilot 901.31 s; converted AC stages about 1°. Collision tolerance 3.5 mm (4 mm gave a 65 k cell).
- Road base (user, 4 Dec: "the feel of every piece of road to match between real life and our game"): untinted the road rendered pale and mottled (shot luma 113-178 whatever the section gain) with crack networks at nearly every spot; the real lanes are an even mid grey, cracks rare, the N-road new dark asphalt with whole white lines. `road-look-auto.py`'s settings: tint [0.66, 0.68, 0.72], `surface.contrast` 0.15, `mouths` 0.3 (0.8 browned whole junctions), paint 0.7 and `finish.paint_fresh` 1 (`road::paint(fresh)`: whole, whiter lines; 0 keeps the worn ones). Main roads (OSM primary/secondary runs and hand-marked stretches) get `condition` new (`roadwear::NEW`, variant 4: no fills, no cracks but the edge's; never drawn by `variant_at`), litter 0.1, tint [0.82, 0.82, 0.84] and no generated damp. A kept look file keeps its own settings: drop its `tint`, `mouths`, `surface`, `finish` to take these.
- No baked damp (user, 4 Dec 2026: "i dont think we should have damp spots baked in, we can have dirty spots baked in, but damp etc is more up to the weather settings a user chooses"): `road-look-auto.py` makes no `damp` ranges (they also set surface id 53 on the collision), the wear texture's damp blotches under leaf litter are gone (`road::texture_long_tuned`); a look's hand `damp` list still draws. Dirt (mouths, hand `dirt`, mud detail) stays.
- Unpaved stage road (`road-look-auto.py --osm`): 100 m or more on a way with a loose `surface` (compacted, gravel... -> grip gravel 17; ground, dirt... or an untagged `track` not grade 1 -> dirt 133) becomes generated sections with that grip, a brown tint [0.85, 0.72, 0.56] over the look's own (about [0.56, 0.49, 0.40] in all) and the rough condition (no mud coat: a pale dry film by design, it drew a sand road); a run carries over up to 150 m with no way in reach (Theux's coarse line) and ends at a paved way. Theux 2026: 346-1268 and 2468-2967 (the onboard's forest tracks); none on Chevron, Wanne, Spa. The same carry joins the main-road paint over short gaps (Chevron 5235 -> 5310 m). An unpaved stretch is a lane (Theux 346-1268 against the onboard): the strip's width prior there is 2.6 m, sigma 0.4, uncapped (`roadfit` `LANE_WIDTH`; the look's loose stretches reach the fit as arcs), and it draws as wear variant 5 `roadwear::UNPAVED` whatever condition it names: the surf pack's gravel photo at full contrast in the look's colour, pale pressed wheel paths, a darker loose middle strip with leaves, the full edge wander, no cracks or repairs, unevenness 4 (the rough road's). Still the road's ribbon: no ruts in the geometry. A grass crown (look `crown`, 0..1 of the width at its widest; `Look::crown`: 0.25 on an unpaved stretch naming none, else 0; `road::crown`) is drawn in the road texture: a ragged band about the middle, its half-width wandering between half and all of the crown's, breaking off for a few metres (about a fifth of the length), in `verge::MUD`'s hue (the verge's November olive-straw) at 0.7 of the road's luma with moss patches and pale blade streaks, the bed showing through by 25-70 % (drawn whole at 0.85 it read as a green carpet); beside it the wheel tracks are 6 % darker than the bed instead of 10 % paler. Drawn only: collision, grip and unevenness as before. Its step (1/20) is part of the material key (`CROWN_STEPS`). Why: the onboard's farm and forest tracks (Theux s 868, s 1133) have a grass and moss strip between two stony wheel tracks; ours were an even gravel bed. Generated damp patches are strength 0.28 (0.4 read as oil blotches on Wanne 5.4 km, Chevron 11.4 km, Spa 1.9 km).
- Surface ids: verges `ground_surface` 113 `Grass_Soft_Dry` (mu ~0.63; tarmac 1.26). `--yards osm`: tracks within half their width
  `Dirt_Hard_Dry` 133, drives, farmyards and unpaved ways `Gravel_Fine_Shallow_Dry` 17, a `surface` tag decides; areas cached
  `<cache>/osm/yards_<E>_<N>.json`; dry ids only. Unpaved-surface ways are not `drivable` (they are tracks).
- Grip ladder (`grip.rs`, collision ids only, by centroid after yards and patches; `physics=` stays tarmac). NGP static friction
  (`rbr-tyre-lab` materials): road 37 1.300, paved edge 45 1.268, damp 53 1.235, dirty 85 1.188, open verge 133 0.840, woods verge
  141 0.800, grass 113 0.700. 45 on the band's edge strips; 85 within 5.5 m of a mouth (to 10.5 m) and on leafy road under crowns
  in 30 m patches; 65 and 69 only where a stretch is patched or rough
  53 in 30 m patches of the look's damp ranges; 133 within 0.9 m of the edge in the open, 141 within 1.2 m under
  crowns; 85 also where a stretch's hand `dirt` of mud or gravel lies and the stretch names no `grip` (`grip::Dirt`: gravel at
  the side it lies at by `roaddirt::fan`, mud over the lane, a share of triangles of `DIRT_COVER` 1.6 x amount x the fan's mean over the triangle's reach across, by an
  even draw per 0.5 m cell; user: "dirt/gravel/bumpy
  tarmac should all be there. Inconsistent grip level is realistic"; damp stays a weather choice: no default). Weather rows from `surfaces::weathers`. One MAP per mesh: the edge band cannot be finer than a column's wedge.

## Road surface

- Road look where nobody set one: `scripts/track-maker/road-look-auto.py ROUTE TREES OUT [--keep HAND.json]` writes the
  sections (125 m) of a road look from the trees of 6 m and more within 15 m of the line: gain 0.446 x exp(-0.078 x trees a
  station) in seven steps 0.13-0.45, litter 0.9 from 5 trees on (0.5 from 2.5), damp 0.4 over 200 m and more of 7 trees
  on, with Chevron's `albedo`, `surface`, `finish` and `mouths`. Fitted on Chevron 2024's 60 hand sections (r -0.76 of
  log gain with the count; made for Chevron it gives a median ratio 0.99 to the hand gains, rms factor 1.35). Without a
  look the road takes gain 1: near white beside the hand sections' median 0.27 (Chevron 2026's first build, km 0-5).
  `--keep` fills only what a hand file's sections leave open (Chevron 2026: 31 carried, 63 generated). `--osm DIR`
  (the cache's `osm`, after a first build) paints edge lines and a dashed centre line where the route runs 100 m or more
  on a primary or secondary way, outside the hand sections: Chevron 2024's N645 comes out 8786-11438 (painted by hand
  from 9685 on; its tertiary roads carry none), Chevron 2026's N-road 7933-10200 as its onboard shows.
- Raised asphalt (`pavement.rs`, `remesh::Layout`): the carriageway stands `pavement::DROP` 0.03 (the LiDAR's
  drop where it shows one, clamped to 0.02-0.04) over the verge with a chamfer of 0.08 + 1.2 x drop + noise (0.08-0.24 m), collision and
  drawn alike. The user asked for a 3 cm lip ("seems to float on top"); the LiDAR's 6.5 cm median read as a floating slab. Relief
  fades 0.7-1.2 m past the edge, skipped on rising banks or within 1-1.4 m of the driveline, flush at gutters, mouths and bridges
  (4 m taper); margin 0.24 keeps the chamfer on the road id. `Layout::allowance` takes the inner neighbour's offset (else a 16-18
  mm kink).
- Roughness: octave value noise (cells 1.6-12.8 m) calibrated by IRI (`iri.rs`: golden car K1 653, K2 63.3, C 6, MU 0.15, 80 km/h,
  250 mm average, RK4; within 4 % of the analytic transfer); `pavement::ROUGH` 1.0 m/km. `pavement::ALONG` 4 m along-column
  smoothing (`Layout::sigma`, other converters 2.0): LiDAR noise was most of the bumps (IRI 5.0 -> 3.0 m/km).
  With a road look the field and the lane's sag are scaled along the road by the wear variant drawn there
  (`roadwear::UNEVEN`: fresh 1, worn 1.5, patched 2.5, rough 4, new 0.8; a hand `grip` of gravel or dirt at least rough's;
  `Look::uneven`, the mean over `look::RAMP` either way, `Pavement::uneven`): the user asked that a bad road "actually feel
  rougher". Without a road look the relief is as before, byte for byte. The field's shortest cell is 1.6 m: finer
  chatter is the surface material's (`BumpAmplitude`, `BumpFrequency`, printed by `rbr-tyre-lab`'s `materials`): NGP's
  tarmac families differ in it (medium 1.6, coarse 2 times fine's amplitude, at a lower frequency) and in friction, so
  a patched stretch's lane is `Tarmac_Medium_Clean` 65 (-1.9 %) and a rough one's `Tarmac_Coarse_Clean` 69 (-3.8 %),
  their paved edge the family's sprinkled id (`grip::WORN`).
- Felt per condition (`pavement::tests::measure`: the band re-meshed over flat ground on a 240 m straight, wheel paths at ±0.75 m
  every 5 cm over 200 m, the terrain's own 3 m/km added; `roughness_per_condition` prints and holds it). IRI with the relief off
  (`relief` 0): fresh 3.2, worn 3.5, patched 5.0, rough 8.1, unpaved 8.1, new 3.1 m/km (`roadwear::UNEVEN` 1, 2.5, 5.3, 9.3,
  0.8, 9.45: the mesh's 3.5 mm chords lose part of the field's index); with the relief tied to the drawn wear (below, the
  default): worn 3.5, patched 6.1, rough 8.6, unpaved 10.3 (fresh, new unchanged). RMS against a 10 m mean 3.1 / 3.5 / 5.1 / 8.5 /
  8.6 mm. The lane's sag (`RUT`) scales with the unevenness only to `RUT_MAX` 2.5: at 9 it sank columns 7 cm against their
  neighbours. Largest height difference between neighbouring lane vertices (orchestrator's bound 45 mm): worn 18 / 24, patched
  24 / 32, rough 35 / 44.5, unpaved 36 / 44.9 mm along / across (grades 1.9 / 2.6 / 3.6 / 3.6 %, no steps); the unpaved lane stops
  at the bound (8.1 m/km, 10 asked; 11.8 gave 10.1 at 52 mm). IRI 8 cannot stay under 3 cm a vertex pair on this mesh (five
  spectra tried: the present one is the best). Fresh and new keep their heights bit for bit
  (`the_fresh_and_the_new_road_keep_their_heights`). The mesh: 5 lane vertices across (1.25 m apart on a 5 m lane), sampled every
  0.25 m along and cut to 1.0-2.4 m by the chord tolerance: a pothole 0.4-0.8 m wide needs about 0.15-0.2 m both ways (about 25
  lane columns): the tied relief below carries them.
- Relief tied to the drawn wear (`relief.rs`, road look `relief` 0..2, default 1; 0 is the surface before, bit for
  bit): heights at the texel the texture draws (`roadwear::patches`, `holes`, `alligator_zone`): open pothole a bowl 30
  mm at pit 1 (flank 0.225 m, grade under 20 %), filled one a 6 mm dome or dish, square and cut a fill of up to 8 mm (2/3
  settled), trench settled 5-12 mm, lips over 0.1 m; a 3 mm RMS short field (cells 0.5 / 1 m) on alligator, 4 mm on
  unpaved. Vertices of their own (`remesh::Layout::feature`, the ribbon takes the same rows): open potholes rows at most
  0.15 m apart and the lane's three inner columns (centre minus a 0.5 m ring on Theux 7.5-8.0: -17 mm mean, was +2);
  utility cuts one row at the top of each lip (the ramp runs out to the band's next row, up to about 1 m); trenches the
  inner columns on their sides, no rows (a wheel path through the middle reads the full fill; one feature has the columns
  at a time, so on the piece 9 of 33 trenches). Squares and filled potholes: offset at the band's own rows only (a square's
  step reads about 70 % across). Cost (collision plus ribbon): the piece 17,620 -> 27,520 (+56 %); per stage from the
  look's condition lengths, upper bounds at a 3 m period: Theux about +50 % (unpaved field 12.5, open 11.9, cuts and
  trenches 15.5, offsets 10), Chevron about +40 %. A row costs about 47 triangles. Frame rate not measured.
- Texture: Poly Haven `clean_asphalt` 2k (user: `asphalt_02` "isn't right"; the video's tarmac is uniform, fine, mid-dark). u once
  over the width, v every median width. Mean colour: the look's `albedo` (else the ortho's grey road pixels, measured per build,
  so pieces differ) x `road::DAMP` x `ROAD_GAIN` 0.97, desaturated by `build::ROAD_KEEP` 0.65. Long texture `road::texture_long_tuned`
  512 x 4096 (~36 m repeat), two leaf levels (0.1 open, 0.9 forest).
- Road look JSON (`look`, every field optional): `tint`, `albedo`, `sections` [`from`, `to` route m, `gain` = `ReRbrLight` a,d,
  `litter`, `road` wear variant], `markings` (`edge`, `centre`; `side`, `style` dashed|solid|warning, `width`; warning is `look::WARNING_DASH` 1.5 m with 0.75 m dashes, about 4 times the dashes per metre of the normal 6/2 m, measured on Chevron s11933-11950 against s12450; a centre marking's dashes start at its own `from`, so two entries over one stretch draw two offset sets and a split line restarts its phase at the seam), `mouths` (mud or gravel
  fans per side-road and track mouth, `road::dirt_texture`; gravel 0.28/0.26/0.22, 0.50/0.47/0.40 read as sand across the road),
  `damp` ranges, `surface` {`tracks`, `leaves`, `grain`, `contrast`, `wear`}, `finish` {`normal` (`ReRbrEffect=BTB_DiffuseBump`),
  `paint`}. `look::Look::parse` floors gains at 0.02, step 0.01 (0.1 and 0.04 made lowering a no-op). One material per gain step
  and key `.1` = leaf level + 2 x wear variant; extra materials must be pushed to `names`, else `materials.ini` omits them and the
  meshes vanish. Overlays take values through `Look::values` (the gain step key gave 5x light). Chevron: tint [1 1 1],
  contrast 0.35, grain 0.6, tracks 0.9, leaves 0.35, wear 1.0, mouths 0.8, normal 1.0, paint 0.2, gains about 0.15-0.78 (road luma
  ~110).
- Conditions read apart (brief "road wear"; lab Chevron 5.95-6.55 with `lab-look.json`, 100 m of each condition; before, all
  five drew the same even grey and gravel 0.2-0.7 drew nothing). Worn: paler (`roadwear::TONE` 1.08), aggregate speckle x1.6
  (`GRAIN`), wheel paths 7 % paler (`TRACKS` -0.6), 3 cracks and one centre seam. Patched: 3 strips and 5 squares plus the cut
  across, 45 % of the fills paler (x1.14-1.24), the rest darker (x0.70-0.86), each cut sealed by a whole dark band (`seal` 0.4),
  12 cracks. Rough: 3 open potholes (a dark pit x0.5-0.6 of wet fines and gravel, a lobed outline of 2nd/3rd/5th harmonics, a
  ragged rim of dark loose stone, sunk in the normal map: `Texel::pit`) and 4 filled ones (darker bitumen x0.74-0.82, a polygon of
  5-7 cut sides) per repeat, 0.3-0.8 m, at the edges and wheel paths; no paler fill (`pale` 0); alligator cracking in irregular
  patches along the wheel paths and edges (`alligator_zone`, under `ALLIGATOR_SHARE` 40 % of the road; Voronoi cells over sites
  jittered across 24-texel cells, 0.1-0.3 m, a quarter of the borders left whole so cells merge), not thinned by the cracks'
  calm stretches; ravelled patches with loose chippings. Why (Theux s 7610 and s 1781 at the driver's eye): a 13-texel net over
  about half the lane read as setts, and a pale round fill (x1.1-1.18, an ellipse) as a manhole cover; Street View (Theux s
  7575-7625, 1700-1750) has worn asphalt broken in places, dark pits and dark fills; no dark wheel bands (`TRACKS` 0); edge
  bites x3 (`BITES`). Fresh and new draw as plain asphalt. `variant_at` never draws rough (a drawn 3 is worn): potholes lie only
  where a stretch names rough (those stretches also lose `grip::WORN`'s coarse id 69).
- Hand gravel (`roaddirt::gravel`, 192 x 512 texels an apron): single grey-brown stones about 2 cm ([0.345 0.33 0.30], about
  1.2x the road's rendered luma; [0.42 0.40 0.355] as an even band read as a cream kerb) over a faint dusty film, their
  density 0.15 + 1.1 x amount at the edge falling off over 0.035 + 0.12 x amount of the width, the reach wandering by half
  and gaps along: 0.2 a sparse scatter at the edge, 0.5 a broken band, 0.7 a dense one. The apron's u runs from the road's
  right edge to its left (`look::cover`): hand gravel and leaves lie on the side they name (they were drawn opposite until
  mirrored; the grip's `fan` was right). Side-road mouths share the old convention (`road::dirt_texture` for gravel mouths,
  `muddetail::mouth_shape` for mud ones): unmeasured, the lab's one track mouth (route 6248, right) draws no visible fan at
  `mouths` 0.3.
- Wear (`roadwear.rs`): six variants (`roadwear::VARIANTS`: fresh, worn, patched, rough, new, unpaved); `variant_at` draws 35 %,
  30 %, 20 % and 15 % of the first four (`SHARES`), a drawn rough turning worn; own seeds, crack walks along edges and wheel
  tracks in stretches, saw-cut repairs (`roadwear::patches`; 3.5 cm seam), wheel paths 11 % darker and 40 % smoothed,
  `road::fine_chip` grain (one hue). Repairs read as tone shifts, not boxes: cut sides wavy (3 cm at 0.15 m); `MUD` and
  `EDGE_DIM` at the rim, alpha over 10 cm so the verge overlaps the rim (the video's lane has soft muddy edges and warm
  brown-grey tarmac: the farm lane's mud mouths carry it, the tarmac itself is neutral).
- Driving distance: worn roads take broad tone drifts (2-3 m across, 4-8 m along, +-7 %) over small blotches (+-2.5 %), wheel bands modulated slowly
  along the road (long polished or damp runs), cracks 0.42 dark (plain variants: 14 cracks, 2 sealed, thinner brush). The render's road hue follows `tint` x `albedo` (median of the eroded road mask, R/G, B/G): Chevron's warm tint [1.12 0.985 0.82] read 1.12-1.14 / 0.79-0.82
  against the video's 1.04-1.10 / 0.86-0.95, so it is [1 1 1] now with `albedo` [0.72 0.655 0.59] (neutral tint costs about 15 % luma: raise the albedo to keep it). Crequy's road reads R/G 1.05, B/G 0.95.
- Edge: `roadwear::edge` bites at most `BITE` 0.015 of the width (0.05 drew a scalloped, broken edge; user 2 Dec "rough but
  straighter", "a little dirty is good, just not broken asphalt"), a worn road keeps `road::WORN_WANDER` 0.35 of the wander; the
  dirt band (0.075) stays. Chevron has the raised edge off (`road_edge: off`, user 2 Dec "remove the raised road thing"), and a
  colour grade `bake/grade-green-s4.png` (`bake/grade-green-lut.py 20 0.95 0.97`: yellow-greens 20° toward green; user 2 Dec,
  "greener, but subtler"; the material grades moved the render 3-7 levels only); grit darkens to `roadwear::MUD` at the rim with
  flecks, `EDGE_DIM` 0.12 (user: "whats that dark line at the transition"); stones 45 % road-toned, 35 % brown, 20 % dark; chips
  no longer brighten (they made a pale 0.3 m rim); alpha dithered per texel. Partials must outnumber clear texels, or a
  translucent material tips into cutout (`scene::alpha`) and dark texels render black: dirt and damp carry an alpha floor.
- DXT hue: dark textures land on coarse 5:6:5 steps (pink, lilac, green blocks). The worn road is stored `road::STORE` 2x brighter
  with `ReRbrLight` / 2^2.2; `rbr_image::encode_fine` is cluster fit and refits every DXT5 block on its mean hue (`hue_refit`,
  `HUE_WEIGHT` 12, transparent texels skipped). BC7 is exact but the renderer reads its alpha as opaque (props use it).
- Paint (`road::paint`): 13 cm edge lines 0.35 m inside the edge where the asphalt (paved less gutter strips) is ≥ 2.6 m (a
  marking is explicit data), beside a gutter 0.12 m inside its inner edge on the asphalt (`look::BESIDE_GUTTER`), 12 cm dashed
  centre (2 m dash, 4 m gap), 4 cm over the collision, drawn only. An edge line's run reaches its marking's end (two markings
  that abut left up to 0.5 m unpainted, Chevron route 11317). Chevron has paint only at 9.7-11.3 km (route m ±30): right edge
  line, a faint thin left line, short dashed centre runs, solid centre 11225-11295. The paint texture's worn white (alpha 0.9
  over a 22-45 % blot threshold, tone 0.62-0.76) with the look's `finish.paint` 0.3 reads as worn paint at 5-30 m (a heavier
  texture drew a broken faint dotted line; the video's right edge line is nearly continuous 9850-11250, faint only about
  10500-10700). Chevron's paved width there: 6.2-6.8 m (PICC edges and LiDAR extents agree), the joint refit says 6.2-7.2.
- Gutters (`gutters.rs`): concrete "filet d'eau" 0.25-0.5 m over the outer part of the paved surface, its outer edge on
  the paved edge, narrowing over 4 m at the ends; the asphalt ribbon ends at its inner edge (`gutters::Inset`), the paved
  edge, collision extent, verge, fences and driveline stay. Why: PICC's road edge (the paved strip's source) already takes
  the strips in; laid outside it they were counted twice (Chevron route 4975-5200: paved 4.6-5.3 m + 0.6 m of gutters
  against 3.2-3.5 m of asphalt between the strips on the 2023 photo, Street View 4.4-4.6 m).
  Collision on the road id (concrete counts as road). Per entry `kind`: `flush` (default) lies on the road from its inner
  edge out, falling at most 8 % where the surface is lower, closed at the paved edge by a vertical skirt (drawn only, the
  texture's dark side) 5 cm into the ground; collision on the same profile, middle 1 cm over (no step). Drawn 3 mm over
  the drawn asphalt (`RIBBON_LIFT` + 0.003); beside it the ribbon's chamfer reaches only 5 cm under it (`gutters::JOINT`)
  and the road texture's u keeps the paved edges, so its dark frayed edge lies under the strip. (At 1 cm proud with the
  frayed edge beside it the strip read as a raised kerb from the seat: Chevron s3566-3600, lab 3.5-4.0 km.)
  `kerb`: `height` 0.10 (0.05-0.15) over the asphalt, `width` the top's, the face to the road chamfered over 5 cm inside
  the top, the back at the paved edge down to the ground; collision the same shape.
  Of two entries overlapping on one side the later owns the overlap (look entries come after the file's): a kerb entry
  replaces a flush run over its metres.
  Texture `gutters::texture` (no cross joints: Street View 2.5-3.0 km looking down shows cast strips): mottled, a dark
  joint line, soil and moss over the outer part in patches, at `CONCRETE` x the road's luma (1.02: from the seat 1.13-1.25
  times the asphalt beside it; flat at 1.1 it was 1.24-1.50). `verge::mute` stops the verge paint beside it and the GPU
  grass's cover is blocked under the strips and 0.05 m about them (`GUTTER_GRASS`, `meadow.block_faces`): with none the
  sward stood on them in clumps (Chevron 2.55 km); at 0.5 m a pale bare band lay between strip and grass, read as a kerb
  (lab 3.0-3.5 km). The verge tufts stay muted beside a gutter (`verge::mute`). Chevron: villages and the cemetery.
- Shoulder (`shoulder.rs`, `road::shoulder_texture`): drawn-only 0.4-0.8 m strip outside the chamfer's foot (mud rim, soil with
  stones, olive blades), none under crowns, not drawn with `--ground-material`.
- `ReRbrSheen` is written but the renderer shades it only on opaque draws; the ribbon is translucent, so damp is diffuse only.
- Dead ends: `asphalt_02` (light, busy; its long crack tiled into an endless wheel-track line), `asphalt_floor`, `asphalt_track`,
  `asphalt_pit_lane`, the original stages' `ho_road01_a`; gains fitted to the video's exposure; `SIDE` 1024 (+12-21 MB a piece, no
  gain at 2-90 m); wheel-track crazing (read as paving); elliptical tar patches (off under wear); a verge feather in
  `verge::paint` (0.5 m pixels); a second diffuse colour on the deck (specular blue-white); a lower `ROAD_GAIN` (a dip in fine
  road detail, cause not found).

## Near ground look

- Ortho tiles: near 128 m at 0.5 m/px, vista 512 m at 4 m/px, far 2048 m at 16 m/px, 8 px margin, cached
  `<cache>/ortho/<m/px>/<E0>_<N0>_<side>.png`, DXT1, planar UVs (row 0 north). Blank images (white or black over 2 %) take the
  mean. `ortho::despeckle` removes white bale wrap (bright colourless components ≤ 12 m²); dark smears are photo shadows.
- The renderer does not pass albedo through: ground luma ≈ 30 + 0.7 x albedo luma, overcast in-scatter lifts low albedo (a
  near-zero blue still renders ~30), road luma follows its gain only as about gain^0.3-0.5, and the exposure follows the view.
- Grades: `ortho::november` (after the road colour is read): straw to pasture green, cool shade to litter brown, pale colourless
  pixels (sunlit shoulders, yards) damped by `road::DAMP` and warmed. `ortho::grade` near step: `GRASS` 0.84/1.09/0.57,
  `DARK_GREEN` (16, 0.85), `DARK_OTHER` (16, 0.55), floor 24, `BLUE` 0.9, `GRASS_LEVEL` 0.75, `SOIL_DARKEN` 0.4 at 0.85, then
  `ortho::KEEP` 0.6 (luminance-preserving pull to grey).
- Land classes (`landclass.rs`): meadow, crop/stubble, plough, lawn, yard, a byte a metre, from OSM land use (`landuse_*.json`:
  residential/garden/park lawn, meadow/grass/orchard meadow, farmland by the ortho, farmyard yard), else the ortho colour over 7
  m; hand patches stamp theirs; none in the 0.6 m edge band. `landclass::broad` keeps only the ortho's broad colour (22 m box)
  times a class tint, `OLIVE_KEEP` 0.35 on meadow and lawn. `soil::paint` adds world-noise variation (tone drift, damp hollows,
  worn field borders, molehills, furrows and crop bands along the field's long axis at 1.5-2.6 m pitch). Grass grows on meadow,
  lawn, crop and verge, not plough, yard or under crowns (`Cover::paint`). In an OSM lawn zone (a garden) the window's
  yard stays yard only where the texel's own 3 m picture is bare (`landclass::decide`): the 7 m window ran a drive's grey
  over the lawn about it, a gravel yard over a whole plot (Theux route 4880 m left, 552 of its 1587 yard texels; the
  aerial a lawn and a 6 m drive). A dry lawn's picture (131 130 117) is a gravel drive's (142 135 126): those patches stay.
- Drives (`landclass::Map::drives`, no hand data): a patch of bare ground in the ortho over 3 m (`bare`: not green, luma
  115-215, saturation under 0.14) of 6-1500 m2, gone after 6 rounds of taking its rim off (under 12 m wide), that runs from a
  house (within 6 m of a dwelling, `buildings.dwellings`) to the road's shoulder, either end by way of a yard the picture
  found, is yard. The 7 m class window blurs a 3 m drive into the lawn about it; a gravel drive and a stubble field are one
  colour (Theux 2441 m: 142 135 126, 1239 m: 145 136 123), so shape and the two ends decide. Roofs are left out (as grey as
  a yard). With a house within 25 m and the road or a track as the only anchors 527 patches drew along Theux, the pale blots
  of a dry meadow among them (1215 m); an OSM track's yard strip is no way to a house.
- A yard reaches the road (`YARD_REACH` 3 texels over the shoulder and the edge band, which the picture cannot class: the
  road's own pale shoulder reads as yard): every drive ended at 2 m of verge (the user, 8 Dec 2026: "oprit", "driveways dont
  all connect well"). On a yard's share the corners have no edge soil, verge band, woods' grass or litter
  (`build::class_corners`), and a yard over 0.5 % of a tile keeps one of its four material slots ahead of the third
  structural class (`detail::slots`): beside a wooded verge the drive's mouth drew as the first slot's leaf litter.
- A class without a slot in its tile draws in its kin's (`detail::KIN`, `class_weights`): bank soil and litter, rock and face,
  the woods' grass and the verge or meadow; else in the first slot. A wooded bank's soil without a slot drew as the first
  slot's grass, a pale green slab (Chevron route 9150 m left; Street View dark earth under fern and bramble).
- A yard is level (`landclass::level_yards`, `YARD_LEVEL` 15-25°): on a steeper face its share turns to plough soil. The
  ortho's pale bare ground on a cut classed as yard drew a grey gravel slab and took the woods' floor off (Chevron route
  9715 m left, Street View dark earth and mossy rock; 5590-5610 m left a whole grass bank, the video's grass). Open: the
  bank's flatter foot and lip there stay a jagged grey yard strip.
- A face is steep over 3 m, not in one triangle (`bank::FACE_SPAN`, `build`'s `steep`: the lesser of the triangle's own
  slope and the ground's over 3 m down its fall line). It feeds the faces' rules for the ground classes: the woods' floor
  taken wider (`bank::on_face`), the yard turned to soil (`level_yards`), a hand verge ending at a cut's face. By the
  triangle alone, the rise under a garden hedge and a drive's edge (single triangles of 20° and more) drew as dark teeth
  of the woods' floor in the lawn and of soil in the gravel (Theux route 6905-6925 m right, /tmp/spa26-notes/lk-j250.jpg
  against lk-j256.jpg; the kin slot rule had made the floor's teeth dark, before it they were faint). The cuts keep
  their floor: Chevron route 9150, 9715, 10200 and 11650 m left look as before (lk-j257-old.jpg, lk-j257-r.jpg, -q.jpg).
- A yard at a house is led to the road (`landclass::Map::leads`): a yard component within `HOUSING` of a dwelling that
  ends up to `YARD_LEAD` 6 m short of the shoulder gets a strip of yard 3 m wide along the shortest way over open
  ground (Theux route 4900 m: Street View's block paving meets the asphalt, ours stopped at 2 m of lawn).
- The survey's drives (`yards::entrance_drives`, with `--picc`): layer 20's property entrance lines (`EPR`, 363 along
  Theux) are a drive's or a door path's edges; two running alongside (within 30 degrees) 1.2 to 8 m apart make a drive
  between them, a yard in the class map (no surface id: they are paved), and barrier ways open across it. They are
  ways of the road network (`network`), so where one meets the road the edge is open; nor is the verge painted where the
  class map has yard 0.8 and 1.6 m out (`network::open_yards`): a band of grass lay between every drive and the asphalt
  (Theux route 4880 and 4901 m beside Street View). Did not work: dropping the
  shrubs on a drive (the hedge's stub drew as a cluster of flat cards, route 4880 m).
- Housing ground under trees: on the lawn class (OSM's residential ground) the woods' litter and the grass's cut-out
  under crowns go by the crown cover alone (`litter::CoverGrid`, 0.3-0.6), at the roadside too: a village's gardens drew
  as brown forest floor under every garden tree (Theux route 4870 m from above, beside the aerial photo's lawns). The
  wide soil band of a wood's road edge (`EDGE_SOIL_WOODS`) likewise needs closed cover (`EDGE_SOIL_COVER` 0.45): beside
  a hedge or a garden's tree it is the open's.
- Detail layers (`detail`, `ReRbrLayerUv`): `--ground-detail` Poly Haven `grass_ground` (2.5 m) and `rock_ground_02` (1.5 m, past
  30-50° on a vertical plane); `--woods-detail` `forest_leaves_02`, `rock_face_04`; surf packs override slots (`mud_grass`,
  `stone_rubble`, `stone_mossy`, `slate_roof`, `render_plaster`, `timber_boards`, `gravel`; woods `leaf_litter`, `rock_schist`,
  `bank_soil`; `SOIL_BANK` takes wooded ground over 12-30°). Each tile's four slots are its four largest pool entries
  (`detail::slots`). Gains are luminance-only except `class_gain_warm` (blue ≤ 0.9 G, red ≤ 1.12 G: the photos' red-green swings
  made magenta smears) and `class_gain_brown`. Steep faces map u = arc length along the road, v = hypot(distance, height)
  (`detail::Along`; a per-triangle plane pick flipped at 45° into diagonal streaks).
- Ground materials (`--ground-material BAND,TINT`; user: "the terrain should be coloured by the textures we place, the photo only
  a little for variation; the photo's colour is for the far backdrop"): each slot's colour photo x the `grade` in its
  `material.json`, height map in alpha (`detail::material_texture`); `ReRbrLayerHeight=BAND,TINT` mixes the layers by height; the
  photo only tints, `colour * (photo / mix of the materials' means)^TINT` clamped 0.25-4. Against tiling `LAYER_WIDE_SHARE` 0.5 at
  `LAYER_WIDE` 0.27, hue wander `LAYER_HUE` 0.07 over `LAYER_HUE_METRES` 17 m (`shader.wgsl` `layered`). The renderer lights near
  ground about x2: targets meadow luma 55, woods floor 26-28, mossy face 32 (`ID@L55`). Packs come from
  `~/rerbr-tracks/assets/catalogue` (ambientCG CC0, `catalogue.py pack`); Chevron `packs/mat7`: meadow Grass006@L55, crop/lawn
  Grass002 @L50/@L48 (Grass005 read flat lime), plough Ground051@L50, yard Gravel032@L70, leaf_litter ScatteredLeaves009@L30,
  rock_schist Rock036@L32, bank_soil Ground023@L28 (Ground047 read red). A pack symlinking `props-index.json` resolves models from
  the linked library (`propmodel::Index::open` canonicalises).
- Woods' banks: the video's are orange-brown leaf litter with fine texture and scrub, moss and ivy mostly on the rock cuttings.
  `bank_soil` = Moss003 (tile 1.5 m) graded warm olive-brown ([0.56 0.325 0.39], luma of L28) gives the texture and keeps the
  brightness; the bank paint's moss patches green it where steep and shaded. Grade [0.46 0.38 0.40] reads all-moss green, [0.66 0.31
  0.36] rust; Ground042/072 change little. Under the verge look the woods' litter starts at 1.2-3.0 m from the edge
  (`VERGE_LITTER_LOOK`) and reaches it only on the patches of `woods_verge_patch` (ramp 0.62-0.85 of the patch noise: a minority;
  at 0.1-0.4 it was nearly all of the verge, an orange strip with a few tufts along every wooded or hedged lane): Street View's
  lanes (Chevron 0.35-1.05 km every 100 m) have 1-2 m of green grass to the asphalt under trees too.
- Woods (ground materials): under crown coverage over 0.5 at `WOODS_REACH` 6.5 m the litter layer takes over (instead of
  `bank::GROW`), verge cards keep the olive (`shade`, `sshade` models) and GPU grass only comes in past `VERGE_GRASS`.
- Woods verge: litter ramps from 0 at `VERGE_LITTER` 0.8 m to 1 at 2.5 m outside the paved edge (`Along::clearance`); beside trees
  the open classes go to `WOOD_GRASS` (pack folder `wood_grass`, Grass006 grade [0.47 0.417 0.65]) within `WOOD_VERGE` 14 m (0 at
  22 m) where crowns within `WOOD_GRASS_REACH` 36 m or trunks within `WOOD_STAND` 50 m say woods. Only beside the road (without a
  distance limit it recoloured a far hillside).
- Bank paint (`bank::paint`): steep ground gets smooth 1.5-4 m patches, no photo luminance (a top-down pixel stretched down a face
  smears every fine pattern): woods `SOIL` [0.93 0.9 0.76] (the renderer warms about x1.16 R, x0.875 B, so near neutral reads
  olive-brown) at `WOOD_LUMA` 19 with moss (`MOSS_AT` 0.7, by aspect `MOSS_ASPECT` and shade `MOSS_SHADE`, ≤ `MOSS_MAX` 0.85);
  open banks `GRASS` 1.0/0.97/0.7 at `OPEN_LUMA` 22; `EARTH` 1.0/0.95/0.35, `CHROMA_BANK` 0.6, `FOOT_HUE` less red, `FERN` rare.
  Woods test: `litter::wood_trees`, grown `bank::GROW`; a steep face (`bank::FACE` 27-37 degrees) takes the crowns
  `FACE_GROW` 12 m wider (`on_face`), in the picture's woods' weights (paint, verge, leaf fall, GPU grass cover), the
  class corners' litter and `bankprops`' faces: a cut's lower face, further from the trees on its top, drew as a slab
  of meadow grass below the litter (Chevron 10.2 km left; at 20-30 degrees a low bump by a hedge lost its grass, 4.65 km). The
  class corners turn `CLASS_LEAD` 6 degrees earlier: lawn triangles were left bare at the rule's edge.
  The trees the hand edits take away (`edits::felled`, `Input::felled`) still count for the ground's crowns (`Input::crowns`:
  floor, paint, grip, shoulders, bank props): a clear-fell is the wood's floor with its logs and stumps, not meadow (Chevron
  13.3 km); a lone field tree taken away is no wood and leaves grass.
- Litter (`litter.rs`): under crowns of trees with 3+ others within 12 m, `LITTER` 1.12/0.95/0.7 x luma held to 32-58, 0.7-1.15 of
  the crown radius; `litter::floor_hue` drifts over 3-8 m. `Crowns::paint_bases` darkens a soft apron round every non-shrub tree ≥
  4 m (radius 1 + 0.03 h, to 2.2x, 70 % to a dark brown).
- Leaf fall (`leaffall.rs`): copper carpet from 0.3 m inside the edge to `REACH` 9 m out under crowns; `STRIP_COVER` 0.55,
  `COPPER` 1.2/.93/.55, `BROWN` 1.02/.9/.62, `LUMA` 30, crowns through `WOOD` 0.45-0.9 (a lone tree leaves no strip), fading above
  10-24° (`BANK`), dark bank foot `FOOT`. With ground materials it barely shows (TINT).
- Verge paint (`verge::paint`, with `--road-texture`): under crowns mud-grass `MUD` 0.9/1.0/0.62 from 0.4 m inside to 1.2 m
  outside the edge at the pixel's own luma held to 8-52 (a floor of 40 lifted a lime band); in the open 0.3 m inside to 0.35 m
  outside of patchy warm grit (x1.0/0.86/0.66) so the field's green runs to the edge.
- Rock (`rock.rs`): class-2 chords ≥ 1 m across, ≥ 55° and rising ≥ 3 m in half of ±2 stations over ≥ 8 m of road (Chevron: the
  9.6-11.3 km gorge; at 45°/1.5 m it fires on soil banks; intensity does not tell rock from ivy). Painted `SLATE` to `MOSS`, one
  hue a pixel snapped to the 5-6-5 grid (`snap`; a test bounds the hue spread), luma 12-24, rock detail over 20°; vegetation
  dropped only inside `--rock-bare`. The face is the smooth 1 m terrain; a LiDAR-following face needs a collision change (not
  done). `--rock-dump` rows are route metres (`lo` + arc ran 41 m short by 9.7 km) with `angle`, the steepest chord rising
  `RISE`: Street View's slate slabs at Chevron route 10.1-10.2 km left dip at 44-51° (missed), the brushy bank at 9.69-9.75 km
  is 41-54° and its mossy outcrop at 9.71 km 63-69° (found); angle alone cannot tell them apart.
- Bank props (`bankprops.rs`, drawn only): per 1.6 m world cell within 9 m of the road under crowns, root fans and stones on faces
  (≥ 22°), sticks, logs and stones at the foot, 3-5 roots per trunk ≥ 8 m on slopes ≥ 20°; generated meshes (+0.84 % triangles),
  BC7 (`propmodel::dds`, DXT1 turned dark colours rust and teal); albedo far darker than it reads (roots (22,17,13)).
- Dead ends: luminance clamps that lifted shaded ortho into pale slabs; a wider verge paint; grass cards off steep banks;
  `ortho::BLUE` against blue near ground (1-1.7 of 7-11 levels); library `dry_branches_medium_01`, `dead_tree_trunk` as bank props
  (3000 triangles each); Comb `Forest-Basic_T` as litter; darker rock paint (fails the DXT hue test); retinting bracken against
  orange banks (the rust is the ground picture and litter, it stays with every shrub class off).

## Far rings and far woods

- `ortho::november_far` (vista and far ring): the near ring's dark step, forest off the photo (`ortho::forest_weights`; the LiDAR
  covers only the corridor) to dark brown-green, `FAR_PASTURE`, then `ortho::calm`: hue from a 3 px blur pulled 0.75 to a palette
  (`CALM_*`, `PASTURE_FAR`, `PLOUGH`, `WOOD_DARK`), luminance blurred + 0.35 detail. With ground materials pastures go
  `MEADOW_FAR` 0.9 to the meadow material's hue at its luma over `FAR_FIELD` 110 (`ortho::far_meadow`).
- Far hills stay pale: the renderer's overcast haze (`GREY_AIR`, fog 150/152/153) decides; far albedo at black still renders luma
  82 against the video's ~50. Needs a renderer haze change.
- No hard colour edges on distant fields: `far_meadow` pulls pasture toward the local mean in two stages (feathered weight over
  `MEADOW_FEATHER` 16 m, local mean over `MEADOW_MEAN` 48 m, then `MEADOW_GLOBAL` 0.5 to the global mean), so parcels read as one
  muted green with soft variation; near-layer borders blend over the blurred class grid (`Map::soften`, 2 m cells, ±32 m,
  bilinear, sampled past `CLASS_NEAR` 40-65 m); litter fades past the roadside only where the crown cover is low
  (`litter::CoverGrid`, 4 m cells blurred ±8 m, litter × (1 - dist-ramp × (1 - cover-ramp 0.3-0.6))): closed woods keep their
  floor at any distance, scattered far trees lose their brown halos (a litter-off toggle proved the halos are the litter layer).
  Dead end: flattening the litter photo's heights fixes far halo edges but moves near litter/grass flips, so near banks grow
  grass patches against the video's brown (reverted: relief is leaf-scale-correct up close). Residual: the dense-stand far edge
  still steps at 280 m grazing (the weights are smooth: minification of the high-contrast litter photo), and the meadow photo
  stayed lime against the video's muted green (pack data): see the bare ground's field look (`far_field`, Open).
- Far trees (`fartrees.rs`): wood, conifer-share and thin-line masks from the vista and far tiles; trees jittered on a grid
  (density by wood x two noises of 40/150 m, none within 9 m of a LiDAR tree) in bands 200-1100 m (6 m grid, x1.25), 1.1-2.6 km
  (11 m, x1.9), 2.6-6 km (22 m, x2.8), drawn to 1.8/3.4/7 km; lines in bands 1-2. `fill` trees via `Models::place_rows`, crossed
  pairs in ONE packed atlas (2048 x 4096) and material, one object per 256/512/1024 m tile (a material per model gave 47 800
  objects on a 0.5 km piece), no shadows. `SOLID` 1.8 alpha gain, `DARKEN` 0.5, broadleaves x `RUSSET` 1.15/1.0/0.8 (lighter read
  frosty or salmon). About +0.4-0.5 ms scene a view.
- LiDAR trees' far cards (`Bands::packed`, `MESH_BANDS.packed` 300 m): from 300 m every model's cards come from one atlas of
  all models at half size (`trees_packed`, shelf-packed, 4 px gutters) in one object per scenery tile; nearer, each model keeps
  its own cards. A material per model drew ~4 700 objects at open views; packed, draws fell to ~1 650 and CPU 14.7-19.8 -> 5.7-6.4
  ms a frame (GPU scene 6.5 -> 5.9 ms); woods views unchanged (~1 000 draws); Textures.zip +43 MB.
- Dead ends: far unsharp mask (`CONTRAST_GAIN`, blotchy hills); `[ReRbrAir] reach=60`; `exposure` 0.7 (darkens ground, not sky).

## Grass

- The sward stays off every paved surface: `meadow::Cover` blocks the stage road's strip (`block`, the verge stations + 0.3 m) and the side
  roads' drawn faces with their flared mouths (`block_faces`, + 0.3 m). Before, tufts stood on a junction's fork (Theux 1850, against Street View).
- Roadside verge (user: the verge read lime and uniform): with ground materials the band's colour is the meadow material (R/G 0.74, lime), the
  GPU grass only adds flecks past 0.3 m. With a `verge` folder in the ground-class pack (Grass006 grade [0.62 0.485 0.51]: olive, luma ~58 like
  the meadow's; none: the build is as before, byte for byte) pool entry `detail::VERGE` takes the meadow, crop and lawn share within `VERGE_BAND`
  2.5-5 m of the paved edge in patches (`build::patches`: two lumpy noises stretched across each other, 1.6 x 4.1 and 4.7 x 1.9 m, plus an 11 m one);
  the woods' litter reaches the edge in the same kind of patches (`VERGE_JITTER` 1.2 m); `grass::fringe` (`Context::lean`, drawn only)
  adds two small tufts (0.05-0.1 m, the short edge; leaning up to 0.12 m over the edge, root off it) per 0.5 m
  station and side in noise patches with gaps (half as many under the woods, shade model; none by gutters, bridges, blocked ground); the woods'
  GPU grass cover comes in from 0.9-2.8 m instead of 1.5-3.5 m (`VERGE_GRASS_NEAR`), except on `build::woods_verge_patch` (the same
  patches), where the crown cover reaches the edge for both the ground's litter and the sward (that sward band was the
  lime strip along the woods' verges, not the ground class, tufts or shoulder); in the woods the fringe's
  and the tufts' green blades and weeds take the shade model. Judge the verge with GPU grass on: `segment.sh` sheets use
  `--enhance all` (no grass, a flat material), `shots.sh` and `video-match.py` use `all,grass`. Edge cover: strip + 0.3 m margin + a texel's dilation
  (grass roots from ~0.3-0.5 m), the renderer's support rule drops clumps within 0.3 x radius of the cover edge. Cost about +0.4 % triangles, +0.1 MB Objects.zip per 0.4 km. Cost +3-6 MB Textures.zip (one material). The video's verge luma is at or under ours: the
  fix is hue (olive-straw) and patches, not brightness.
  On an unpaved stretch (`Look::loose`, `build` `on_lane`) there is no grass verge under the crowns: the litter reaches the
  lane's edge and the GPU grass keeps the woods' weight there (Theux's forest lanes in the video: earth and leaf litter to
  the wheel tracks).
- Roadside sward (`sward.rs`): each station side has one kind over `REACH` 8 m from the paved edge, read by the tufts, the GPU
  grass's cover and the ground's verge band: `rank` by a hedge, scrub, wall or barrier (a band: Verge heights below), `mown` by
  buildings and `grazed` in the open (cover fine, no olive band), `verge` under the side's own crowns, `none` (no grass). Closed
  wood (`sward::default_kind`): a side whose first 8 m are under the woods' crown discs for `CLOSED` 0.7 or more (`crown_share`,
  16 points per station) is `none` (litter to the edge), after barriers, scrub rows of non-`fill` shrubs and buildings (the
  understorey's `fill` shrubs alone made 70-100 % of the closed woods' stations rank). The road look's `verges` (`from`, `to`,
  `side`, `kind`, route metres) override it per stretch (converted to the cut's arcs with the look's other lists,
  `cli::hand_lists_to_arc`). The fine sward is 0.11-0.16 m (`meadow::FULLER`.1 0.95: at 0.7 the pastures read as bare texture from the seat, review notes
  Theux 1128 and 2505; at 1.2 as a rank field); a wire fence ranks 0.5 m about it (`WIRE_MARGIN`), a hedge or wall 1.5 m; no band where the sward on the fence's line
  is mown (hand or default, the sward set first): over Theux's hand-mown left verge (route 7575-7820) the band stood as tall
  tufts 1.5-2 m out. Evidence: Theux 7.45 and 7.63 km left, pasture short to the asphalt in the video; thinning the cover
  instead left blobs and a hard edge at 8 m. Chevron's verges outside the fences are uncut in the video and want `verges`
  stretches, not a default.
  What draws a short side is the GPU cover, not the tufts. (1) The renderer's reach ring: a cell on a zero cover texel beside a
  grass texel grows (`rbr-render` `Cover::reaches`) with class 0, all tall pieces, so a 0.5 m band of rank tufts ran along every
  paved edge whatever the kind; the renderer now gives that cell the most of its four neighbours' classes (`Cover::class`), and
  the cover sets a rank or verge texel beside the strip to `meadow::RANK_EDGE` 10, so those sides keep their tall edge and short
  ones have none. (2) The short sides' and the field's fine share was capped at 0.96: a tall tuft about every metre (the renderer
  keeps a tall pick at twice its row's share, six tries). Now `meadow::Sward`: mown and lawn class 1.0, grazed and any field of
  grass past the roadside that is not crop pasture (`PASTURE` 1.0, tussock patches 0.45 over noise 0.6-0.66, about a fifth),
  crop, verge, rank and hedge or wire margins as before. Tufts: none on mown (`place`, `strips`, `fringe`), the fringe on grazed
  0.3 as often and half as high (`FRINGE_GRAZED`). Default rank needs a barrier point or two shrubs in the 6 m square
  (`SHRUB_ROW`), not one bush. A `none` side's ground is the woods' litter under or beside crowns, else the plough class's soil
  (`build` `class_corners`; it drew the meadow's flat bright green). Open: the meadow/plough class boundary's texel steps show
  on even turf (Wanne 0.31-0.44 km left; the tall tufts hid them, a tussock margin on the cover did not change them).
  A fence the build draws (surveyed, OSM or hand) within `REACH` on a grazed or verge default side splits it
  (`sward::Map::new`'s `fence`, searched out every `FENCE_STEP` 0.25 m): `verge` from the edge to the fence, the field's own
  beyond (no kind: pasture unless crop; tufts and the verge band take it as short). Order: hand, rank, mown, fence verge,
  crowns verge, grazed. Known limit: this rule makes Theux 7.63 and 7.78 km left a tall band to the fence where the video's
  pasture is short to the asphalt.
- Verge heights (40 spots on both stages' video and Street View against the full builds): the video's verges are short
  (0.05-0.1 m) for 0.3-0.5 m from the asphalt nearly everywhere; pasture short to the fence with a fringe at the wire; clipped
  hedges and village hedges short to the foot; wood edges 0.1-0.3 m broken tufts; rank 0.4-0.6 m only as a band about 1 m wide
  against scrub or bramble. So every kind but `none` is short at the edge (tufts `grass::SHORT_EDGE`: at most 0.1 m within
  0.3 m, rising to their own height over 0.5 m; GPU cover texels within `meadow::EDGE_SHORT` 0.75 m of the strip fine, the
  renderer's ring takes them); `verge` tufts x`VERGE_HEIGHT` 0.55 (0.14-0.41, mean ~0.24 m) over the fine GPU sward (the verge
  is not the GPU's rough class: its tall row is 0.25-0.57 m); `rank` tufts x`RANK_HEIGHT` 1.15 (mean ~0.5 m); grazed no tufts,
  fringe 0.3 as often. Default (`sward::default_kind`): mown by a building first (a village's hedge mown to its foot), rank at a
  barrier or scrub row, none under a closed wood, verge under lighter woods or by understorey rows, else grazed; a fence ends a
  grazed or verge side; a rank side is laid as a band (`sward::RANK_BAND` 1 m before to 0.5 m past the first hedge, wall or rail
  line, non-`fill` shrub crown or fence out from the edge, grazed before it, the field beyond; grazed where none is in reach). A
  hand `mown` or `grazed` stretch takes no hedge, wall or wire band (`Side::spares_lines`). A hand stretch's `height` (0.03-1 m)
  sets its tufts' height to the edge, its GPU cover tall from 0.25 m. Open: clipped against rough hedges are not told apart (a
  band stands at both).
  Under the woods (`Cover::shade_roadside`): within `sward::REACH` 8 m of the strip a texel that is fine (or the short
  edge) is cleared with a chance rising from crown coverage 0.25 to 0.75 (`SHADED`, the `WOODS_REACH` 6.5 m crown measure
  the ground's litter uses); a rank band keeps its grass. The pale mint band under crowns (Chevron s1460, s14190, s14300)
  is not this cover: an all-zero cover map leaves it pixel for pixel, grass off it is the ground; the renderer grows those
  blades by a path not traced. It is the renderer's bare-ground colour (`far_field` keeps the ground's own near the eye with
  GPU grass on; branch track-maker/render-mint 12fd32ea, not merged); the sward's kinds are right there (Chevron 13.2-14.0: the
  338 grass verge sides are wooded with crowns 1.5-2 m back, verge share 0 at s13394 left, where the video has dark green
  growth, not litter; the shade's cover off changes nothing on screen).
- Forest floor (20 spots under trees on both stages' video and Street View): the real sides under trees are litter, soil, moss and
  ivy from the asphalt (dense woods) or from 0.3-0.5 m of short grass (wood edges, tree rows over banks), sparse 0.15-0.3 m tufts;
  ours drew a 2-4 m lawn to the trunks. `sward::default_side`: a `wooded` side with a crown disc over its first `VERGE_CROWNS`
  2.5 m (`FLOOR_OVER`, one 0.5 m sample) is `none` under a closed wood, else the forest floor (`Side::floor`, kind `verge`, the
  strip's width), before buildings, barriers and scrub; a wood standing back keeps `default_kind`; a hand stretch wins. The
  floor: litter whole `FLOOR_RAMP` 0.4 m past the strip, `FLOOR_STRIP` 0.1 m with the litter patches under dense crowns (8 m
  share >= `FLOOR_DENSE` 0.6), 0.2 m and no patches beside lighter ones (draws about 0.4 m continuous); no olive band, GPU cover
  0, tufts `grass::FLOOR_KEEP` 0.15 of 0.15-0.3 m, fringe x0.3, no strips. The crowns are the woods' (`litter::Crowns`): Chevron
  s1460 right (a house, a willow) has none within 8 m and stays mown. A hand `verges` stretch of any kind but `none` owns its
  side's ground over the whole reach, canopy or not (`sward::Side::owns_ground`: no woods' litter): Chevron s2440-2500 left (hand
  mown), where Street View has short grass 4-5 m to the trees. Up to a cut's face: past `bank::FACE` (27-37°, with
  `CLASS_LEAD`) the woods' litter comes back (`bank::face_share`); a hand grazed strip at the foot of the rock cut drew
  the whole face under full crowns as the woods' grass (Chevron route 11.56-11.75 km left, Street View brown litter and slate
  over a 1 m grass strip). The floor holds along a side (`sward::smooth`): a default station
  is floor when most of its side's stations within `FLOOR_ALONG` 10 m pass the floor test (closed woods count, ties keep its own),
  its strip by the most of those; a closed wood keeps `none`, a hand stretch is left out and ends the count (per station it
  flipped in 5-15 m blocks with hard seams). Where a floor meets a default's grass the ground (litter, patches, olive band)
  blends linearly over `FLOOR_BLEND` 6 m about the seam (`sward::blend`, `Map::floor`, `build::mix`); tufts and GPU cover still
  switch at the station. Not at a closed wood or a hand stretch.
- The road look's `rails` and `gutters` lists take the `--guardrails` and `--gutters` files' entries (same fields, read by their parsers) and join those lists in `cli.rs` before the route metres become arcs.
- Verge tufts (`grass.rs`): crossed pairs (`trees::card_count`: two square views make a pair, 4 triangles), procedural blades
  (`grass::atlas`), `LODOut` 80 m, no collision. A candidate every 0.5 m 0.6-3 m outside the edge, kept by `KEEP_DENSE` 0.4 on a verge,
  0.9 on rank, none on grazed or mown (heights by kind and the short edge: Verge heights above), by the side's sward kind; width `ASPECT` 0.55-0.9 of height; mix
  grass/straw/weed 78/12/10 %, heights 0.25-0.75 m; `grass::GAIN` 0.58. A tuft clears the edge by half its width + 0.15 m
  (`grass::Context::clear`); none on yards, footprints, stubs; walls and fences block within `WALL_GAP` 0.35 m.
- `--tuft-cards DIR`: photographed clumps `DIR/<key>-<card>.png` (`grass`, `straw`, `weed`, `shade`; `grass::photo_atlas`); v1 are
  Poly Haven `grass_medium_02` b-e and `nettle_plant` rendered by `assets/tools/bl_cards.py` (`grass_medium_01` renders black).
  With materials (user: blend into the ground, less contrast) they take the meadow material's mean (`grass::photo_target`,
  `WEED_OF_MEADOW` 0.9, `STRAW_TINT`, `CARD_CONTRAST` 0.7) and cards `grass::material_palette` (`MATERIAL_TIP` 0.85,
  `MATERIAL_BASE` 0.6), olive under woods.
- Strips (`grass::strips`): three rows of long single cards 0.8-2.6 m off the edge, `STRIP_KEEP` 0.15 in open fields.
  `--verge-grass tufts` drops them: side-on they are boards, at an angle wedges (user: "wide grass things along the track").
- GPU grass (`meadow.rs`, `--grass-fx`): near and vista tiles carry `ReRbrGrass=1`, `settings.ini` the section, `Textures.zip` a 1
  m cover map (row 0 south) and an 8 x 2 atlas (`meadow::CELLS`: row 0 tall tufts with seed heads, dock; row 1 fine sward, clover,
  fallen leaves; thin tapering blades, 7-colour palette; `TONE` 0.74, `meadow::KEEP` 0.5), drawn as albedo. Without it the stage
  grew none (its ground has the road's class under `ac_NNNNN` names). Gaps by noise (`GAP` 0.33, `EDGE_GAP` 0.08, `RAGGED` 0.06,
  `Cover::clumped`); with materials `Cover::close_sward` closes them. Margin 0.3 m off the strip (`Cover::reaches` grows a texel:
  0.1 m put blades 0.4 m onto the asphalt). Thins over 25-45° slope, on rock, to 0.6 on stubble; in woods over `VERGE_GRASS`
  1.5-3.5 m from the edge.
- Cover byte = fine-sward share (value/254, 255 default, 0 none; `fine_share`: lawn 0.92, else rank tall tufts by the road, 0.3
  to `RANK` 3 m rising to 0.8 at 8 m (short grazed field), the slow noise moving it by `TUSSOCKS` 0.8 (tussock patches)); `MARGIN` 1.5 m either side of fences, hedges and walls (not guard rails) is rank too (`Cover::rank_along`); the noise is 0.6 of an 11 m one and 0.4 of a 4 m one; renderer side `grass_made.wgsl`, `grass/made.rs`, old stages unchanged. `[ReRbrGrass] tint=PNG` (grass pixels' mean colour,
  walls (not guard rails) is rank too (`Cover::rank_along`); the noise is 0.6 of an 11 m one and 0.4 of a 4 m one, `TUSSOCKS` 0.8; renderer side `grass_made.wgsl`, `grass/made.rs`, old stages unchanged. `[ReRbrGrass] tint=PNG` (grass pixels' mean colour,
  smoothed ±4 m) with `TINT_MIX` 0.2, only without ground materials. With materials the blades take the meadow material's colours
  (`detail::material_samples`, `meadow::atlas_with`, `MATERIAL_RAMP`).
- Fuller sward: the renderer's clump count is set by its cell, so the pieces stand `meadow::FULLER` (tall row 2.0: rank verges
  0.3-0.5 m; fine 0.7) times their base height and width (at 0.2 m the lime material showed between them). Seed heads are
  November's, thin and grey-brown (`seed_head`; the pale tan panicles read as orange flowers at 10-30 m); dock 0.1, fallen leaves
  0.15, clover 0.25 of a piece's pick; the dry tall cells (straw, brown, pale) 0.3 like the green ones; `DRY_SHARE` 0.75 in the
  tall tufts (dead stalks in the rank verge and tussocks), 0.12 in the sward. Grass luma 0 to -5 %, no collision change.
- Renderer limits: atlas grass is capped at 48 clumps/m² (`Fx::density`), so clump size is set by the cell; its support rule
  leaves about 1.5 m bare at the paved edge.
- Dead ends: brighter strip palettes (hard boards); a nearer strip row (cleared); smaller `size=` or clumps 0.55-1.2 (sparse under
  the cap); darkening hand lawn patches (the bright lawn is the class slope).

## Trees

- Detection (`trees`): CHM on 0.5 m (class-4 max minus the tile's class-2 ground), tops by Popescu-Wynne variable window, crowns
  by steepest ascent drawn at `CROWN_GROW` 1.15 x the equal-area radius; kind by the crown's ground-return share (≥ 0.25
  broadleaf; provisional); none where over 0.3 of the crown's returns are class 1 or 9. Canopy no crown reaches is filled (`fill:
  true`, tallest pixel first, radius 0.2 h broadleaf or 0.12 h conifer, 1.9 radii apart): 90 % of canopy covered, Chevron 39 910
  trees. A leaf-off sparse-crown pass found 2 more trees (dropped): the bare trees the video shows near 5.25 km have no returns.
- Default pool (`--tree-models`): Poly Haven CC0 `fir_tree_01` a-c, `pine_tree_01` a-c, `tree_small_02`, `jacaranda_tree`, baked
  to cards with cut-outs from `textures/<material>_alpha_1k.png` (the glTF's JPEGs have no alpha). Broadleaves in pre-graded
  `TINTS` (one material per variant, no per-instance colour); 60 % of trees take their 40 m cell's draw; model, turn and ±5 %
  width hashed from position, height the LiDAR's. `island_tree_02/03` dropped (small models enlarged 8-10x: flat trunks, giant
  leaves).
- Tree set (`--tree-set FILE`): role -> `[{path, node?, weight?, state?, wood?, min_h?, max_h?, grade?, sat?, shade?, bark?, up?,
  cards_only?, row?, vertex_colour?, variant?, stand?, jitter?, base_grade?}]` under `asset_dir`; named roles replace the default
  lists. `sat` (default `TS_DESAT` 0.3) is colour kept after the grade; `shade` the stand twin's gain; `row: back` keeps a model
  out of `FIRST_ROW` (= `EDGE_REACH` 16 m); `vertex_colour` multiplies maps by each primitive's mean `COLOR_0` (the gravel pack's
  maps are white; tree entries opt in, shrub roles always take it, times `SHRUB_COLOUR_GAIN` 1.8);
  `variant` grades one model several ways (`ts:folder:node#name`, one bake); `jitter` makes three copies (gain
  0.9/1/1.1, hue ±3 %); `stand` lists mixes; `bark` gains bark against the leaf grade. Grades apply after the cache. Manifest
  grades are absolute: they do not follow `LIGHT` or default-grade retunes (that left every manifest shrub 4x darker once).
  Chevron's grades are fitted to target hue/sat/value by `gen_manifest.py` beside the stage-local copy (spruce hue ~120, yellow
  57, green 66, brown 34, rust 28). Sketchfab triage results: local `TRIAGE.md`.
- Stands (`stands.rs`, on with `--tree-set`): warped Voronoi cells of 55 m (45 % take a 130 m cell's mix), mixes yellow 38, rust
  6, brown 8, green 26, bare 22 %; in woods 60 % of rust and brown stands turn yellow or green; 85 % of trees take their stand's
  entries and state weights. Entries are filtered by stand before the size narrowing (else every tall tree took the broadest dome
  oak). Birch weight 1, back row only; the yellow stand's first row is black poplar 74105. User: tree-by-tree changes read as "a
  weird colour mashup", "too much olive".
- Woods are in leaf in the video, so woods placements take the stand mixes with full doubled and bare halved, and half of the woods' bare stands turn yellow or green
  (`stands::WOODS_BARE_REMAP`); filler broadleaves take `FILL_CROWN_GAIN` 1.3 so crowns touch; with `--tree-scatter` the understorey stands under every stand (bare ones 0.9)
  and `stands::infill` adds a drawn-only twin beside 75 % of filler trees 40-170 m out; root flares are half the size (`rootflare::GAIN` 1, `ZONE_MAX` 1.6). Far-tree band 1 denser: +13 % triangles, no visible gain.
- States full/half/bare: woods 4/2/4, open 4/3/2, within `ROADSIDE_OPEN` 30 m woods take the open weights; trees ≥ 12 m outside
  woods never bare. Half crowns keep `TS_HALF_KEEP` 0.55 and bare `TS_BARE_KEEP` 0.12 of leaf texels in tufts (`thinned`,
  `cull_clumps` on meshes; twigs grown into the card atlas, `grow_twigs`, `TWIG_SEEDS` 0.05, depth 5); `twighaze::add` grows 110 x
  `twigs` branchlets (1-2 m curved ribbons ending at leaf cards) on half-leafed meshes, whose sparse cards read as flies;
  `treeset::airy` keeps `AIRY_KEEP` 0.4 of a bare scan card's crown texels (solid beige walls before).
- Conifer only in a conifer stand (`treeset::conifers_in_stands`, on the survey's trees before the edits, 6 Dec): a survey
  conifer with fewer than `CONIFER_STAND` 3 detected (not fill) conifer crowns in its 3 x 3 cells of 10 m, or with them
  under half of the detected crowns there, is a broadleaf, its crown at least 0.2 h (2-4 m). The leaf-off ground share
  (`kind_at`, the fill's over 2 m) called tall narrow broadleaves in lanes and broadleaf woods conifers and the wall rule
  drew them as cypress columns: hand re-kinds of `zz-chevron11/14`, `zz-theux11` 45 of 51 turn (all hand re-kinds 116 of
  140), 38 of 40 trees checked in spruce stands stay (Theux 2.65-2.8 km left, Chevron 14.3-14.4 km). Conifers Chevron
  17 669 -> 13 333, Theux 9 791 -> 7 286. Not separated: the broadleaf front row of a spruce wood (`zz-theux04`, 13 of
  15 stay conifer); the bake holds no returns or intensity to tell them.
- A hand kind wins (`TreePlacement::hand_kind`, set by a `tree_adds` entry or a `tree_edits` entry's `kind`; in memory only):
  `conifers_in_stands`, the lone-conifer `CONIFER_GROUP` and the `OPEN_CONIFER_BROAD`/`FILL_CONIFER_BROAD` roll leave it
  (a lone hand conifer at Chevron s6124 left drew as the claw-rooted field oak).
- Conifers: crown radius ≥ `CONIFER_ASPECT` 0.2 h, width `TS_CONIFER_WIDTH` 0.7-2.6 (narrow LiDAR crowns made spires);
  `FILL_CONIFER_BROAD` 0.6 of fill and `OPEN_CONIFER_BROAD` 0.2 of open conifers draw as broadleaves (LiDAR said ~31 % conifer
  where the video is mixed), none in a spruce plantation (`SPRUCE_STAND`: 4+ detected crowns in the 3x3 10 m cells, 70 %+
  conifer: they drew as lime broadleaves where the video has near-black walls); trees ≥ `MATURE_CONIFER` 12 m take the broadest
  family; cards `CONIFER_LIGHT` 1.3 top, 0.65 bottom, 0.7 inner.
- Crown fit: a model's foliage starts at `crown_base` (2nd percentile of cut-out vertices); trees are enlarged and sunk so it
  starts at `CROWN_START` 0.3 (broadleaf) or 0.12 (conifer) of the height. `crown_fill` measures the foliage share of the card
  (`tree_small_02` fills 0.5 and drew half-width lollipops); broadleaf width 0.5-2.2; `FIELD_CROWN_GAIN` 1.25 outside woods;
  broadleaves over `BIG_TREE` 9 m take a broad model; ≥ `TALL_BROADLEAF` 20 m take models whose foliage starts at ≥ 0.4.
  A tree with `WOOD_NEIGHBOURS` 6+ trees in its 3 x 3 cells of 10 m (`stand_density`) takes its stand's mix; a hedgerow's own
  promoted trees (`Source::Hedge`) count for one another only: a 31.7 m field oak beside a grown-out hazel row drew as a
  stand's thin leaning stem (Chevron s 11054).
- Colour: `treeset::lit` multiplies the default grades (`GRADE_CONIFER`, `GRADE_BROADLEAF`, `GRADE_SHRUB`, `GRADE_BRACKEN`,
  `GRADE_NEAT`) and `TINTS` by `LIGHT` 3.4 and colour offsets by `LEAF_SAT` 0.45; `SHADE` 0.85 dark twin for fill trees and trees
  with 14+ neighbours in 3 x 3 cells of 10 m (`stand_density`); `TINTS` `bark` 0.25 (0.4 made bare crowns beige sheets);
  `BARK_HUE` 1.08/0.95/0.75 (lilac at 1.05/0.95/0.85, tan at 1.1/0.95/0.7); `graded_leaves` gives non-leafy texels grey-brown
  (bark went ochre); bare grades G ≥ R (R>G>B bark turned pink under the sky light). Very dark atlases do not render dark: grades
  of 0.035-0.09 came out pale sage, beige or mauve-grey.
  Plants under 1.5 m (ferns, bracken, low cover) do not follow their texture on screen: the fern grade halved (texture mean
  31 to 17) left Chevron s8200-8350 right's pale sage fronds as they were. The renderer lights them as tufts
  (`rbr-render` `foliage::GRASS`), so their colour is the renderer's to fix, not the manifest's.
- Woods canopy: the video's big woods are gold and olive crowns with dark twigs; ours were flat pale cream. A tree-set
  entry's `"wood": true|false` draws it only in a closed wood (`CLOSED_WOOD` 280 trees in the 5 x 5 cells of 30 m, ~125 a
  hectare) or only outside one; the copies are the same models, so every pick (and collision) stays. Stand density (fill or 6
  neighbours) made wood strips and a farm's group gold. Twig haze `NEAR_TWIG_TONE` 28/25/22, `REDUCED_TWIG_TONE` 40/36/32
  (52/47/42 rendered a pale grey-lilac mesh). Chevron t19d: woods copies sat x2.5 (cap 0.85), blue x0.75, bark x0.6, but the
  green ones (gravel pack, maple yg/olive, ash fg, red oak and field beech halves) x1.5: at x2.5 near big leaves went lime.
  video-match canopy sat 0.21-0.29 -> 0.30-0.41 (video 0.22-0.55). Cost: Textures.zip +27-39 MB a piece, Objects.zip +0.3-6.5
  MB, about +1.5 ms a frame in the woods (noisy). No effect: changing `crownmesh::GAIN`'s four values.
- Cards (`trees::CardStyle`, `treeset::CARD_STYLE`; the shared default stays VIEW 256 square for Assetto): 512 texel views (2x
  supersampled), conifers `tall` 768 (a square view squeezed spruce whorls 2.7x into vertical streaks); `trees::relief` depth
  shading (mean kept); `crown` passes after the cache: `finer`, `shade`, `bleed` (empty texels take leaf colour to 6 texels so
  mips do not mix the picture mean), `clumped` (`CARD_GAP` .2, `CARD_RIM_GAP` .13, `CARD_LIT` .6). Cache
  `<cache>/trees/<folder>__<node>.png`.
- Near models (`treemodel`): default voxel (≤ 1800 trunk triangles in one flat colour, ≤ 600 foliage voxels, `NEAR_VERSION`),
  within `TREE_MODEL_RANGE` 40 m and `NEAR_REACH` 20 m of the line (fill 6 m); `Method::DETAILED` (`--near-detail`: bark atlas,
  900 voxels, ~6.6 k a model); `MESH` (trunk by quadric edge collapse to `MESH_TRUNK` 5 k, seams, boundaries and boles kept,
  stopping short where it must, else commit 1's clustering to 15 k when lower: 18 Theux trunks stop short, median 14.7 k;
  foliage to 15 k; `drop_inner_twigs` drops thin twigs wholly inside a full-leaf crown, innermost first, to the target; twig
  haze 10 k; 60 k vertex stop; bump `NEAR_MESH_VERSION`); `REDUCED` (`REDUCED_SHARE` 0.10, trunk clustered to 6 k, haze 400, quads
  grown; bump `REDUCED_VERSION`); `SHRUB`. Theux s 2.6-3.2 km full 27.0 -> 24.0 M, reduced 4.9 -> 1.6 M placed triangles;
  no change seen at 10 m. The renderer culls placements by visibility cell, not each by distance:
  every instance of a visible cell counts, so near reach, not range, bounds the cost.
- Bands (`--near-mesh`, the user's rule): a tree within `ROADSIDE_BAND` 40 m of the paved edge is its mesh to `MESH_FULL` 100 m,
  the reduced mesh to `MESH_REDUCED` 200 m, two crossed cards beyond, packed from `MESH_PACKED` 300 m (`treeset::crossed_pair`); every other tree two crossed cards
  (4 triangles). Writer `write_banded(.., Bands)`, `Prototype.lod`. Cost: GPU scene 1.5-1.8x (woods 4.4 -> 7.8 ms at s 7500),
  frame triangles 2-3x. `crownmesh::toned` gives broadleaf meshes four stacked atlas copies (gain .55-1.5) by place in the crown
  and drops ~20 % of cards in noise hollows (the meshes were the dense blotchy wall at 15-100 m).
- Screened trees (`Models::screen`, the user's rule 14 Dec: as little as possible may change in view): a near-band tree whose
  crown stays over `FRONT_ROW` 15 m from the paved edge, with `SCREENS` 2 crowns of 1 m or wider between its trunk and the
  road, is its reduced mesh from 0 to the reduced band's end (`~inner` twin), so it never swaps meshes in view. Chevron:
  6050 trees. Chevron's woods, offscreen 3440x1440 Ultra, GPU ms at s 8400/10500/11300/13000: as built 25.4/24.6/26.0/21.3,
  screened 23.2/20.8/23.3/20.0; whole meshes hidden 15.7/14.7/17.0/15.6, every tree hidden 11-12, reduced meshes or cards
  hidden under 1.5 less, shrub meshes hidden 1-3.5 less, `lod_reach` 1 (not taken: switches nearer) 0-4 less. Measured by
  the trunk (8 m, 9899 trees: 21.7/17.4/20.6/18.5) a screened crown hung over the road at eye height, its reduced mesh's
  grown leaf quads in view (s 8400). Tried and dropped: the same for shrubs (crown over 6 m off the edge, behind 2 crowns, as
  cards from 0; Chevron 21.5 k shrubs): 22.6/20.3/22.4/19.1, under 1 ms more, and the bushes behind the fence at s 10500
  read darker and flat. Theux: 2853 trees screened.
- Chevron's cost by geometry (17 Dec, the user's drive: Chevron 15.9 ms mean against Nechanice 9.6, prepass 3.2 against 0.8,
  pixel passes alike): placements x mesh bytes of the 0 m objects, 28.9 GB as built. A meshed broadleaf placed under
  `SMALL_TREE` 8 m is its 4 card views from 0 m (`~star` twin, Chevron 3868), `MESH_TRUNK` 5 k -> 3 k and `MESH_FOLIAGE`
  15 k -> 10 k, the bracken's stems above: 17.1 GB. GPU ms at s 8400/10500/11300/13000: 20.8/18.4/21.3/13.0 ->
  18.8/16.7/19.8/13.8 (13000's sun +0.3: the small trees' cards cast from 0 m); hedge-lined road s 13250 ahead/left/right
  34.2/34.9/32.6 -> 26.2/25.2/26.0, sun 16.6 -> 11.2. Tried and dropped: conifers behind the front row as 1024 px cards from
  0 m (1324 trees, no gain, sun +0.5). Open: the full beech and birch scans keep 20-31 k (their collapses stop short at 15 k).
- Woods cost (the user's drive, 3440x1440 x0.87, RX 9060 XT, its perf log and replay re-rendered offscreen over s 7100-7300 against
  edited object lists): live GPU frame 30 ms in the woods at 7.0-8.5 km against 10-11 open (scene 14.2, sun cascades 6.3,
  reflection cube 3.9). Reduced meshes to 200 m instead of 300 (`MESH_REDUCED` 200, `MESH_PACKED` 300): scene 14.1 -> 11.2, cube
  2.9 -> 2.4, sun 5.1 -> 4.7, frames identical. Banded reduced meshes and cards past the mesh write `SunCascades=0` (sun 5.1 ->
  4.3, identical): the renderer ignores `ShadowCaster` (only `SunCascades=0` leaves the cascades), so every object cast, the far
  trees too (outside the cascades' reach, no cost). No gain: full meshes to 50 m (-0.4 ms), cards to 200 m (-0.2), the far woods
  out of the cascades. All the tree cards hidden: -0.6 ms; all cards and reduced meshes hidden: scene 9.2.
- Edge trees: the bake (`trees::off_road`) drops trees as shrubs within 3 m of the route line (it used to drop every tree within
  road half + 1 = 5.5 m, about 2.5 m past the paved edge: Chevron 9.0-10.0/3.0-3.2 km lost 100 of 355 LiDAR trees within 8 m of
  the edge, the 1-3 m trunks). A rebake can move trees a stage's hand edits stand against. Where the route line lies 3.5 m or
  more beside the drawn road (Chevron 9.5-9.6 km right) trees are still missing by the same rule. In `clearing::clear` a trunk
  within `BLOCK_SIDE` 0.3 m of the asphalt goes, and a `fill` shrub within `EDGE_REACH` 8 m of the edge under a LiDAR crown of
  `CANOPY` 4 m+ goes (lab 9.4-10.1 km: 958).
- Woods over lanes (paved under `clearing::LANE` 4.5 m; centre-lined roads are 4.25 m+): `clearing::clear_lanes` keeps a
  trunk `LANE_TRUNK_GAP` 0.6 m off the asphalt (1 m elsewhere), stands a crown over the asphalt at that gap instead of dropping
  it, and leaves broadleaf crowns whole; a blocked near model turns (8 headings, `UNBLOCK_TURNS`) before it moves back. Why,
  Chevron s600-1400: of the LiDAR's 51 crowns within 2 m of the edge the bake keeps 14 (`trees::off_road` drops within 3 m of
  the route line), the clearing cut 57 crowns and moved 33, and the near test moved 153 of 170 models back (median 0.9 m) and
  left 17 out: the "boughs under 3 m" rule moved whole trees, cut nothing. Now (lab 0.5-1.5 km) the clearing cuts 2 and moves
  2, and the near band leaves 9 out.
- Lanes under closed crowns (`treeset::cut`): a lane's blocked tree that no turn clears stays at its LiDAR place, `+x`
  toward the road, with what of it lies past 1.5 trunk radii on that side and under `LANE_CLEAR` 3.5 m + 0.3 m over the
  road cut away (foliage triangles with any corner in the zone, bark with its middle there; the reduced mesh and the cards'
  texels the same), at a 1/16 of its height (`CUT_LEVELS`), at most half of it (`CUT_MOST`: a 6.7 m maple cut whole on
  the road side lay on the bank like a felled tree, Theux s1785 L, run 68; at 3/4 too); only then it moves. Clear height from the video at Chevron s730 (opening top 2.2 m over a 1.1 m camera). Each (model, level) is
  Lab: 20 trees cut on each of three pieces (Chevron 0.5-1.5 and 13.2-14.0, Theux 2.0-2.5 km); instanced near triangles within ±3 %,
  near objects +10-35 % (cut twins are single-instance models; +60-70 % with no cap, where 121 trees were cut on Chevron 0.5-1.5).
  Trunk radius is the 10th percentile 3-12 % up (the median there was the large maple's low boughs).
- Clearing (`clearing::clear`): placements against the paved edge; shrub cards `SHRUB_GAP` 1 m off (cut, moved ≤ 2.5 m, or
  dropped); trunks ≥ 1 m; crowns starting under 4 m keep 0.5 m; tall broadleaves may overhang; inside bends (radius < 60 m) shrubs
  over 0.9 m within 2 m move back or are cut. `clearing::blocks` (`Roadside::probe`, `BLOCK_LOW/HIGH/SIDE`): a near model with
  vertices 0.3-3 m over the asphalt or within 0.3 m of it draws as cards
  (a 4 m / 1 m window took the verge trees' boughs over the lane for trees in the way); `Models::unblock` moves the trunk out in 0.5 m steps to 2
  m, then narrows the crown x0.8 up to 3 times, then drops it within `BLOCKED_DROP` 8 m (a 16 m-wide card stood beside the
  driver). `COARSE_EDGE` 0.5: a flat trunk with median edges over 0.5 m at its size draws as cards (0.3 made one card wall);
  `COARSE_TEXTURING` 1.5 m for the petiolate oak's textured trunk.
  A hand hedge's shrubs inside the clearance are moved or dropped point by point: keep a hand line its half width plus
  1.7 m off the paved edge (Chevron s4392-4492 right, a 5 m row 2.5-4 m off the driveline, moved 1.1 m out).
- A tall hedge row draws as a row of drums: the renderer's rule, not the layout. The row at Chevron s4392-4492 is laid
  as one run of 25 tall sections 3.94 m apart, headings along the line, shears of 0 to 2 steps (placements dumped from
  `hedge_rows`); side on, each section is shaded dark at one end and light at the other with a hard edge at every joint
  (/tmp/spa26-notes/lk-j242.jpg, lk-j243.jpg). `rbr-render`'s `foliage::crown` takes a plant piece from 1.5 m high and
  no wider than 1.5 times its height for a tree crown and points its normals out of an ellipsoid about its middle
  (`Crown::apply`, half the mesh's own normal kept): a tall section (4 m long, 3.2-5 m high) passes, a low one (4 m long,
  1.6 m high) does not and keeps its hull's normals. The same at s605-662 left (clipped 3.2 m) and s7005-7070 right
  (4.5 m). Read from the code and the pictures, not checked by a renderer test. Open: the renderer needs to be told a
  hedge section is not a crown (no material key says so today); a section long enough to fail the test would be 11 m
  and more for a 5 m row on a diagonal.
- Closed woods beside the road (review notes Theux, 9 of 43): a herb layer of GPU grass where the crown cover is 0.5 and more,
  over two thirds of the floor in patches, class 170 with its own green in the tint map (`meadow::WOOD_HERBS`, `WOOD_HERB_COLOUR`;
  class 64 read as straw hay); first-row broadleaves of 12 m and more take `treeset::TUNNEL_GAIN` 1.35 on the crown radius so the
  canopy closes over the lane; undergrowth graded green in tree set t19f (`fern` [0.30,0.36,0.14], `shrub` [0.24,0.29,0.13]).
- Forest edge: within `EDGE_REACH` 16 m cards narrow by `EDGE_WIDTH` 0.62-1.0 and `EDGE_THIN` 0.1 of fill shrubs are left out
  (LiDAR crowns tile the canopy into a curtain).
- Feet (`treeset::foot_sink`): every tree sinks by terrain-at-centre minus the lowest drawn height (8 points on a `0.25 + 0.025 h`
  radius; drawn faces are flat cells under crests) plus `min(0.04 h, 0.3)` m, ≤ 0.9 m and 12 % h; shrubs ≤ `SHRUB_MOST` 6 %;
  broadleaves also `ROOT_SINK` 0.04 h + slope x 1.2 m (`ROOT_MAX`). Bake: `pinch_flare` (stamp ` flare3`) pulls in "mangrove"
  flares, `rootflare` adds 5 buttress lobes to straight trunks (zone `max(4 x trunk radius, 16 % h)` 1-2.4 m,
  `rootflare::VERSION`). Stilt roots (`rootflare::pull_stilts`, stamp ` stilts1`, run instead of both): base 0.3-1.2 m median
  radius > 2 trunk radii (q25 at 2-4 m) and in < 20 of 24 directions about the foot; pulled to ≤ 1.25 trunk radii about the
  2-4 m axis, faded out over 2-4 m. Only `petiolate_oak_tree` of the Chevron set's 17 broadleaves; claws gone at Theux s570, s4475.
  Roots (`treeset::root_exposure`, in `finish`): a near model's vertices within `ROOT_BAND` 1 m of its lowest and past `ROOT_OUT` 1.3 trunk
  radii from the axis must not stand over the lowest drawn ground below them: the tree sinks by the excess + 0.03 m, ≤ `ROOT_EXTRA_MAX` 0.8 m
  (drawn only; proof.py collision unchanged). On 9.8-10.6 km 17 % of 1245 near trees had roots over the ground (median 0.18 m, max 1.9).
- Solitary crowns (`solitary::merge`): the leaf-off LiDAR detects half a field oak's crown and the canopy fill covers
  the rest with small trees (s 5999: a 14.9 m crown of 5 m and five fill crowns; 13224 three fill crowns, no detected one),
  so the video's lone giants drew as clumps of slender trees. A clump of touching crowns (discs within `GAP` 0.5 m) of at
  most 10, all broadleaf, on one side of the road, its tallest detected crown (else tallest fill) ≥ 10 m, at most 2 detected
  and those no more than the fill (or 2 overlapping within 0.75 of their radii) and reaching ≤ 13 m from it, is one tree:
  the main crown, the clump's height, radius `min(reach, 0.75 h) / FIELD_CROWN_GAIN`, `Source::Solitary`. The tree set
  draws it full, outside its stand's mix, on the broadest model alone (0.95 of the widest span), never as a tall stem.
  Chevron: 169 clumps took 444 fill crowns. Collision changes where a merged clump stands within the trees' collision reach
  (5.88-6.5 km: 9 trunk colliders out, 8 in). Still missing: 6447, 6896 (no clump the rule takes), 13224 (a third crown
  13.5 m off).
- Dead ends: `--species DIR` (generated species trees replacing the tree models): tried, no gain over the Poly Haven and tree-set
  models in the open (blobby, lighter, +94 MB textures), removed; `scripts/track-maker/species-trees.py` stays (it also generates
  the hedge sections and models a tree set can name). Sketchfab rejects: non-native species, wrong season or
  form, Lombardy poplar (columns), full red oak 39138 (rust mushrooms), `crataegus_3`, `hawthorn_tree`, `hazelnut_bush` (flat leaf
  planes), fir_tree and Norway spruce 1943 (spires), gravel beech and hornbeam vertex-colour grades (salmon). Blue leaf gains (the
  blue is the renderer's). `--tree-scatter` was too sparse to hide trunks
  until the understorey under every stand; Chevron has it on.

## Shrubs and hedges

- Detection (`shrubs`, in `trees`): a 1 m grid seed whose 2 m disc holds ≥ 3 returns (class 0 at 0.5-3 m; class 4 under 3 m only
  where none reaches 3.5 m within a metre), densest first, 2 m apart, none near class 1/9. Elongated seeds (axis ratio > 4) are
  fences unless ≥ 30 returns (hedges; the histogram is bimodal, 5-10 against 125-160) with a mean ≥ `HEDGE_MIN_MEAN` 0.8 m (wire
  fences 0.6). Height the highest return; `SHRUB_CLEARANCE` 1.5 m from the line. Leaf-off returns miss hedge tops:
  `SHRUB_HEIGHT_GAIN` 1.3 (cap 3.2) via `shrub_gain` (1.0 under 0.9 m to 1.3 at 1.5 m); hedges ≤ `HEDGE_MAX` 2.8 m and 1.3 x their
  highest return.
- Understorey: in a wood (`wood_cells`) class 0 counts from 0.3 m and class 4 to 2.6 m, kept within `UNDERSTOREY_REACH` 28 m
  (`fill: true`). `understorey::fill` seeds more at build time (1.8 m grid under `litter::wood_trees`, 3-28 m out, 70 % kept, exempt from the clearing's fill drop, which took 4,900 of Theux's 5,247 within 8 m; half
  low bracken in `GRADE_BRACKEN` atlases). `shrubs::tidy` drops lone shrubs under 1.0 m; of the fill within 10 m on ground
  steeper than 0.6 it keeps `BANK_KEEP` 0.8, upright (at least 1.2 m, 0.55 of the radius): a card sinks by the drop across its
  radius, so low wide bracken vanished in a bank's face, and with all fill dropped the banks were bare litter. Still thin
  (Chevron 9.0-9.2 km left: a handful of bushes on 100 m of face, the fill seeds under crowns only): a bank's scrub wants its
  own seeding on `bankprops`' faces, or a stage's `covers`.
- Cards: 8 triangles, no collision. `treeset::bushy` composes each 512 texel view (`SHRUB_VIEW`) from mirrored copies
  (`shrub_02`'s own card is one thin sapling); `organic`/`clump` cut 3-5 lobes and satellites, ragged outline (`SHRUB_RAGGED`),
  gaps (`SHRUB_HOLES`), lean and spread (`SHRUB_LEAN`, `SHRUB_SPREAD`), 9 twigs. Looks per 12 m cell `#shag`, `#shagyellow`,
  `#shagbrown`, `#shagbare` (weights 4/2/1/6: November's roadside bushes are mostly bare twigs; `shagbare` 70 twigs, plain tree-set shrubs 40; the bush cache is keyed by `TS_COMPOSE`, bump it with a look change); open broadleaves under 8 m (`SMALL_CROWN`) take full/half/bare 2/3/4, larger ones 4/3/2; `hedge_shape` (height x0.75-1.25 over 9 m, 9 % openings); within `NEAT_REACH` 12 m of a building
  `#neat` trimmed boxes (`rounded`, `NEAT_CONTRAST` 0.8, `NEAT_WIDEN` 1.4, `flatten`). On slopes shrubs sink by the drop across
  `SLOPE_SINK` 1.0 of the radius and low cover (`SLOPE_LOW`, < 1.5 m) narrows (flat card bases stacked into terraces).
  A fill shrub over `PLAIN_STRETCH` 1.6 times every plain model's height takes a hedge look as roadside shrubs do: the
  0.9 m plain model drawn 2.3 m stood as a star of streaked leaf blades (Chevron route 11640 m left).
  `Models::load` skips `add_shrubs` when the manifest names every class (an empty list meant
  all, and the default boxes drew beside the manifest's).
- The tree set's `hedge` entry Hazel (autumn)_74 reads olive-brown at grade [0.30 0.27 0.13], sat 0.6 (grade [0.3275 0.3275 0.2233], sat 0.45 drew a pale grey-green "foam" bush; tan [0.34 0.29 0.14] read yellow, [0.26 0.22 0.11] too dark).
- Shrub meshes (`--near-mesh`): within `SHRUB_BAND` 15 m of the edge, the plant's light mesh (`Method::SHRUB`, stems ≤ 400,
  foliage ≤ 1200 triangles, `<bush key>.shrubmesh`) to `SHRUB_MESH_RANGE` 60 m. Neat boxes and hedge side cards stay cards.
  A stem collapse that stops short clusters to the shrub's budget (`Method::short_trunk`; the trees keep `CLUSTER_TRUNK` 15 k):
  at 15 k the golden dewberry's bracken kept 11.6 k triangles on 7.8 k placements, 30 % of Chevron's near geometry; now 1.7 k.
- Tall hand hedges: a hedge shrub draws at most `HEDGE_MAX` 2.8 m (the LiDAR's 3-4 m 'shrubs' are small trees) and a row's section scales at most `MAX_SIZE` 1.5 (about 2.85 m). An edits `hedges` entry of 3.5-5 m therefore implies a height trim along its line, as does every `trimmed` hand hedge (`edits::hedge_trims`, before the edits' own trims; level when trimmed, down to 0.85 let grow: without a trim a clipped hedge away from houses drew as a flailed field row under twig crowns), and a row of mean `hedgeset::TALL_ROW` 2.6 m or more is laid in its species' tall section (`TALL` 4 x 3.4 x 1.5 m at size 1, to 5.1 m): one volume (courses of the 1.6 m section drew a wall of slabs with a seam, a dark foot band at each course and a stepped top). A trimmed hand hedge's `type` names its clipped species (`Species::clipped`: conifer, thuja, leyland, cypress, spruce, yew; hornbeam; beech; privet, laurel, box; carried on the implied trim's `type`); by the row's hash Street View's dark conifer wall (Chevron 2.65 km) stood as copper beech.
- Hedge look: the face picture is 4 x 4 m and laid from the foot up (`hedgebox::FACE_METRES`; foot band, stems and thin spots stay a 2 m face's), so a tall section shows one foot. A clipped section (`shag` 0) is its hull alone (`CLIP_TOP` 0.98, swell 0.2 of a rough one's, lumps `CLIP_LUMP` 6 cm, rounded over from 0.72 of its height by `CLIP_PROFILE`, its top wandering `TOP_CLIP` 0.03, normals leaning with the lumps' slope) with foot tufts: no top tufts, shoots or face cards (they stood as spikes and flat cards), and a trimmed row's sections are cut level (`calm` 0). A trimmed hawthorn, blackthorn or hazel hand hedge takes the lane picture on cut sections (`ClipLane` twins `cut`). A rough section from `OPEN_FROM` 2.6 m keeps its hull to `OPEN_HULL` 0.68 and stands `OPEN_TUFTS` 14 leaf tufts a metre in the upper third, its top swing `OPEN_SWING` 0.45. Every picture's hue is pulled to its mean (`HUE_KEEP` 0.45, lightness kept): the red share's spread over 4 px blocks is 2.0-2.4 x100 against the video's 1.5-2.0. Beech leaf [34, 29, 23] (the lane hedge's lightness; the video's November beech is a light russet [151, 129, 89], R/G 1.17; R/G 1.5 drew orange, [28, 23.5, 20.5] near-black). Odd shapes wear the face mirrored. An untyped clipped row is hornbeam (hash 10-15 of 20) or the lane's cut thorn (`HedgeSet::kind`); copper beech, privet and conifer only where an entry names them (user, 6 Dec; the build's `hedge rows: ... untyped` line counts them). A rough row's closed end (shag from `ROUGH_END_SHAG` 0.5) rounds off as a shrub does, over `ROUGH_END` 0.6 of its height and at most `ROUGH_END_LENGTH` 0.35 of the section; a clipped row keeps its flat face: with it every rough row seen end-on stood as a cut column (Theux 1.84 km left, lk-j145a against lk-j158a, and 8.56 km). Open: the beech hedge's HSV saturation is above the oaks' beside it. The near-black faces are the renderer's light: a hull is lit as an opaque wall (sun on its sunward face, sky and bounce only on the other; crowns and tufts get a wrap and light through), Theux s6638 sunward face [86, 91, 63], shaded [24, 29, 21].
- Hedge rows: a row is laid in equal steps (`round(total / length)` sections; `width` scales depth too, so an odd last section drew deeper) of sections whose tops end at one of `hedgebox::LEVELS` 3 levels: neighbours share the level at a joint (smoothstep between, sines of 3-7 half waves zero at the joints), the level chosen by noise along the row (`LEVEL_SPAN` 4 m), so the top wanders with no period and no step on level ground (one rounded top per section drew a chain of sacks). Open ends reach `TIP` 0.04 into the neighbour with the picture mirrored. A run's ends are `_end{level}` / `_both` sections closed by a flat face of the sides' picture at its size, rounded over `EDGE` 0.14 of the height (an ellipse cap drew a drum with a fanned face); a run shorter than `SHRUB_ROW` 1.5 x its height is `_round`, a dome. Pictures keep `LIGHT_KEEP` 0.35 of their luma spread (clipped), rough faces `ROUGH_LIGHT_KEEP` 0.7 (clipped 0.35 read rough rows as paint); face crops luma std 14.3 near (video 12.3 in shade). The bright green box at Chevron 1.46 and 4.9 km was the tree set's `neat` card box (ivy entry, tags `neat*`, painted by `hedgeleaf::species`, its cache stamp blind to the colours): `treeset::NEAT_CARD` keeps 0.42 of its chroma at 1.35 x. Open: rows split by the source show their closed ends side by side (Chevron 4.72 km left).
- Chained sections: a run's clipped sections are chained: each starts where the last ends (on the ground again past `hedgeset::RESTART` 0.25 m) and is sheared toward the ground at its own end (`SHEAR` 5 % steps to `SHEARS` 4; the twins `KEY^+N` made when first laid, each holding its picture), over `hedgebox::SKIRT` 0.8 below the base; joints step 0 m on 5-15 % grades, valleys and rolling ground (level sections stepped 0.3-0.5 m). A rough top wanders over `LEVEL_SPAN` by `LEVEL_REACH` 1.8 levels of `LEVEL_SWING` 0.22, `TOP_ROUGH` 0.1: a 60 m row's top ranges 0.2 of its height; faces lean `LEAN_ROUGH` 0.2 m and bulge `BULGE` 0.16 m; 3.3 % more triangles a section. An `overgrown` entry overrides the build's trimmed look by a house (a hand `trimmed` trim stays); a read body is at most `treeset::READ_BODY_MAX` 3 m and its crowns take heights over the entry's range. Open: a flailed row at 20-40 m still reads as a flat dark wall (Theux 8.9 km); on a slope along the row the level sections still step at the joints (Theux 8.26, 8.58 km).
- A hand hedge is a row of its own: `hedgeset::Point::own` (from the trim over the shrub when it is `trimmed` or has a `min_height`; 0 for a generated shrub) and `rows` chains only points of one `own`: chained into the generated row beside it, the row's species was the first point's, so a trimmed hand hedge's `type` was lost. `Species::clipped` maps hawthorn, blackthorn and hazel to the flailed lane hedge (`ClipLane`). An unnamed trimmed hand hedge takes its species by the hash of its own first point, so a copper beech (near soil brown 45, 37, 21) can appear where none was meant (Theux 5.85 km left: open). A row of a hand hedge's or a trim's points (`own` != 0) has no hashed section gap (`hedgeset::Spec::whole`).
- A hand hedge's `height` is over the drawn ground under its line, not over the road: `edits::apply_trees` stands each shrub at `ground(e, n)` with the entry's height and its row's sections take those heights. On a bank it reads high from the driver's eye (Theux s2446-2475 left: a 1.4 m privet on a bank 0.6-0.8 m over the verge has its top 2.0-2.2 m over the road). Write the height over the bank's top: the video's height over the road minus the bank. No `height_from: road` option: the implied trims (`edits::hedge_trims`) are one height a segment, so a height over the road would need a trim height that changes along the line.
- A said height holds: every hand hedge implies its trim (`edits::hedge_trims`; a clipped one level, one let grow down to 0.85), a trim of any kind makes its shrubs a row of their own, and such a row that is not neat, has no `overgrown` entry and is under `hedgeset::LANE_TALL` 2.4 m grows out at its said heights: the body is the row's heights (a lane row's is 2 x, 2.2-3.8 m), its shoots reach `SAID_SHOOTS` 1.3 x the mean (4.5-6.5 m), no standards. By the hash a 1.3-2.2 m entry drew flailed, low, or a 3 m body under 5 m crowns (Theux 7.3 km: a 4 m tower for 'about 2 m'). Open: the step at 2.4 m (a said 2.5 m draws the lane row's 3.8 m body under crowns). A `hedges` entry let grow at 2.45 m and at 4 m both draw the lane row's 3.8 m body (`LANE_BODY_MAX`) under 4.5-6.5 m crowns every 9-16 m (Theux s8750-8850 by the lane); off the lane (over `LANE_REACH` 8 m) the hash draws it 0.9 m under 3-5 m trees (60 %) or flailed at 2.2 m. Hand shrub `tree_adds` are no hedge: no trim, each capped at `HEDGE_MAX` times its shape (0.5-1.3), and a line of them is a row by the usual rules (zz-theux17's 4-5.8 m hazel and hawthorn at s8905 make rows of mean 1.75 and 1.93 that rolled flailed low and grown out). A height over 3.8 m by the lane needs an `overgrown` entry (its crowns take the entry's range). No edit drops an OSM hedge by its way id except `remove_osm`: a hand `hedges` entry drops every standing shrub within its `width` of its line (`Hedge::covers`), a `remove` disc cuts hand rows too.
- Hedge rows (`--hedge-sections DIR`, `hedgeset::rows`): hedge shrubs (not fill or cover, ≥ 1 m; trimmed from 0.5 m) chain at
  links ≤ 2.3 m; a path ≥ 6 m with 80 % of the chain within 2.9 m is a row; trimmed blobs are cut into rows one at a time;
  leftovers become capped stubs (`hedgeset::stubs`, the nearest row's species within 8 m, never a lone beech). `place_line` lays
  3-5 m sections in equal steps (`MIN_SIZE` 0.75), hiding shrubs within 2.1 m. Trimmed
  rows are clipped meshes (`hedgebox.rs`: `Shape` wander of height ±15 %, depth and lean, `HULL_TOP` 0.9, `LUMP` 7 cm, ends
  `_end{level}`/`_both`/`_round`, crown tuft `fringe` 9 a metre) with a procedural tileable leaf picture (`hedgeleaf.rs`, 2048
  x 1536, `relief`, `THIN_AT`), species beech, privet, hornbeam, conifer (`TRIMMED_CONTRAST` 0.8).
  `leaves.json` beside `hedges.json` names ambientCG `LeafSet` scans per species (`cut_leaves`; drawn ellipses read as rice
  grains).
  Untrimmed rows of mean 1.7 m or more (`hedgeset::WILD_FROM`) are no sections but a clipped foot (`WILD_FOOT` 0.9 m) under
  tree-set broadleaf crowns on their points (`treeset::hedge_rows`): small trees 1.3x, 3-5 m every 9-17 m, standards 1.5x,
  4.5-7 m every 20-60 m where a point is 3 m+ (5-10 m spacing cost Objects.zip +10.6 %). Where the LiDAR has a row low that the
  video shows tall (6200 right: 1.7-2.5 m against 3-6 m), a stage edits `overgrown` entry (`{polygon, height?: [lo, hi]}`; rows
  with most shrubs inside, untrimmed only, trimmed ones give a warning line) forces the same crowns path; with heights it is a row read off the video, a closed mass: its body takes the lower height (2.2-3.8 m) and the crowns stand every 5-9 m (`READ_SMALL`; Chevron 1.2 km, a 5 m tunnel in the video, stood as a 3 m hedge with a crown every 9-16 m), and the body is laid three deep (`READ_SPREAD` 1.4 m either side at 0.8 of the height, only where 1.2 m clear of the paved edge, `READ_CLEAR`: the survey's stems stand 5.7 m from the driveline and the growth reaches the lane; one row left 3-4 m of bare verge, pieces TM_try_c12/c12d); judge the evidence on a
  `video-match.py pair` (5500 left looked tall on the unmatched 50 m frame, not on the matched one). The dark stubs right of 5100
  are `neat` by `NEAT_REACH` to a farm's footprint. Privet is a generated section (`species-trees.py --hedges --hedge-species
  privet`); Chevron's `hedge_sections` is `rbr-tracks/assets/species-hedges2` (old sections plus privet).
- Hedge types (user, 2 Dec: maintained and unmaintained, big and small): `hedgeset::upkeep` keeps each untrimmed row one way by
  where it stands, its LiDAR mean and its hash: `Clipped` (garden, by a house), `Flailed` (`ClipLane`, `LANE`; lane 1.5-2.4 m,
  field 1.3-2.2 m, `kept_height`), `Low` (`ClipTwig`, `TWIG`: 0.9-1.5 m, twigs and see-through foot), `Overgrown` (`ClipWild`
  body, lane 2.2-3.8 m, under hedgerow trees). Lane rows 50/35/15 % grown/flailed/low, 2.4 m+ always grown, under 1 m never;
  field rows under `WILD_FROM` 65 % low. Faces: `LANE` leaf [30,36,25] size 0.0095 (7 cm leaves: 4.7 cm read as static at 10 m),
  `TWIG` [32,35,26] 0.008 (R/G 0.92-0.95, B/G 0.75-0.82 in the match, the video's hedges 0.82-1.1 / 0.74-0.89), `wood` twigs at
  three depths. Rough faces (`shag` > 0) get `hedgeleaf::billows` (a jittered grid of domes, 6 across 4 m, lit on top, dark
  gaps, the top 30 % lighter than the foot, mean kept) and thin spots `THIN_CELLS_ROUGH` 16 x 14 (pockets of 25 x 15 cm; the
  clipped 9 x 23 read as a camouflage print at 20 m); the box's top billows (|sin| of 1.3, 2.3, 3.7 m) and its lumps 2.5x deeper
  at `shag` 1; all of it scales by `shag`. Hedgerow trees (`Source::Hedge`) are full/half/bare 1/2/6 (`HEDGEROW_STATES`: full
  crowns that low were tan leaf cards). The tan straw bushes were the tree set's grades (shrub_02 [0.4,0.34,0.17]);
  `bake/tree-set-t15.json` greens and darkens shrub, hedge, bramble and scrub grades. Open: long flailed rows still read as flat
  boxes (6198); the video's 4-5 m wall at 12826 is loose bank shrubs here; the face is stretched with the instance (sections are
  1.6 m, lane rows up to 3.8 m): streaks on tall rows.
- Hedges on banks: a box stands on the lower of its two faces' feet (it stood on the centre's ground, the downhill
  face floating: grey slabs on the cutting at s 9637), and a shrub on ground steeper than `HEDGE_STEEP` 1.0 (45°, over 1.4 m)
  is no hedge's, it stays a bush (0.7 also took the bank-top lane hedge at 12777). Drawn only (proof PASS, 9.45-9.75 km).
- Hedge shape: a field section's top is `Shape` swells (1.2-3.3 m, x1.6 at shag 1) plus short steps (0.3-1.7 m, `PER_METRE` 3.8); the "pyramids" at 6250 were the long swells (flat `Shape` = a flat box). Trimmed looks come from `buildings::Set::dwellings` (houses of 50 m2+, not sheds or barns) within `NEAT_REACH`; trimmed stubs of 2 shrubs or fewer are dropped (`NEAT_STUB_MIN`: boxes in pastures).
- Surveyed hedges (`--barriers osm+picc`): the PICC's `HAI` lines stand as even rows (`barriers::stand_hedges`): the
  shrubs within 1.6 m of a line are taken up and one stands every 1.2 m on it, 3-60 m from the route, as high as the
  tallest taken within two stations (1.4 m where the LiDAR has none); the rows then become sections as any hedge. Chevron
  2026: 10.2 km of `HAI` within 15 m of the line, 77 % of it had a plant within 2.5 m, but as loose bushes that chain into
  no row; piece 3.55-4.35 km: 802 shrubs taken, 2303 stand, 874 sections (777 before). Open: their height is the leaf-off
  LiDAR's (the 4 m wall at 3537 stands 2 m), and a neat hedge the survey lacks (3640 right) stays scrub. Changes what stands
  by the road (sections collide as before).
- Renderer facts found on hedges: a mesh's x and z span half the section length either way; the shader turns a back face's normal,
  so thin triangles need straight-up normals; v reads down the picture from row 0; the writer draws every placement's card quad,
  so a near section's atlas must be clear.
- Trims (edits `trims`): clamp drawn heights in a polygon, `trimmed` draws `#neat`; `objects.json` keeps pre-trim heights.
- Ground cover (edits `covers`, `cover.rs`): bracken, bramble or scrub cards on a jittered grid (steps 1.4/1.6/1.9 m, heights
  0.5-0.95/0.7-1.3/1.0-2.0 m), through `clearing::clear`. Hand covers on steep banks were the "brown shelves" at 8.0-8.75 km.
- Reference (local `rerbr-tracks/assets/reference-hedges/`, `READS-AS-REAL.md`): November beech and hornbeam keep russet leaves; a
  leaf reads one by one to ~10 m; fuzzy shoots over a flat cut top; see-through foot; field hedges low, flail-cut, standards every
  20-60 m.
- Dead ends: `--fab DIR` (Quixel/Fab willow, boxwood and dead shrubs as shrub atlases; Fab Standard License, local only): tried,
  read like the Poly Haven shrubs, no gain, removed (Fab trees ship no textures). `fir_sapling` (verge is deciduous);
  `shrub_03/04` (sprigs); generated sections as `hedge` role shrubs (squeezed into cypress slabs); thinned section meshes
  (`Method::MESH`: opaque brown squares); neat reach 16 m and darker `neat` entries (black blocks); a placement rule against
  "extra hedges" (density, height, slope, offset overlap between extra and ok spots; misses trace to alignment and survey dates);
  a flat 1.3 height gain.

- Leaf state of broadleaves (survey: ~50 % full, 10 % half, 40 % bare): `stands::MIXES` give about 48/10/42 and every broadleaf over 8 m follows its stand,
  tall roadside trees included (they were never bare, and half crowns were 3x too common); small crowns lean bare. Bare twigs: `BARE_TWIGS` 1.5 on the leafy meshes.
  Bare and half crowns grow a twig dome (`twighaze`: branchlets plus single-ribbon tufts at the dropped cards' places, drawn after the grade in
  a fixed mid grey-brown `TWIG_TONE`); bare atlases are halved. Colour (olive/yellow/orange 40/40/20) and the bare list are manifest data. Each extra
  entry or variant is its own atlas (about 4-8 MB): keep the lists short.
- Near view (findings 291-296): a broadleaf of `SMALL_CROWN` 8 m or more in the first row (`Reach::First`), not a hedgerow's, takes
  no bare weight (full or half; a bare stand's turn half): the roll drew giants by the road as bare grey trunks where the video has
  green crowns (Chevron s8070, s8523 left, s10472 right; Theux s2700-2830). Bare broadleaves within 14 m fell from 82 to 23 of 354
  (Theux 2.6-3.2) and from 113 to 16 of 478 (Chevron 10.3-11.1); the rest are small crowns and hedgerows. A long-bole model
  (`TALL_BASE`) is drawn at most `STEM_WIDTH` 1.3 times its own width: the width scales its trunk and lean too, and the forest scans
  widened 1.9-2.2 to a broad LiDAR crown stood as thick grey leaning trunks (Theux s3076 right). Open: the 40 m LiDAR conifers with
  9-12.8 m crowns at Theux s3095-3110 are re-kinded broadleaves drawn as the ash scan at size 1.66; at width 1.09 the trunk is thinner
  but still leans, the scan's own lean at 40 m. A hand `kind: conifer` on a 32.9 m LiDAR broadleaf (Theux s2828) draws a spruce; the
  s2758 "claw-rooted oak" (finding 296b) was not reproduced.
- A hand leaf state holds (finding 300, `TreePlacement::leaves`, before the field-giant rule): a `tree_adds` broadleaf is
  full, a `tree_edits` entry's `leaves` (full, half, bare) sets any tree's, a hand tree included; hand broadleaves at
  Theux s2700-2800 right rolled leafless by their place and no edit could say otherwise.
- Twig domes by range: near crowns (5-25 m) get finer, more branchlets, zigzag tufts (strips, 45 % of the tufts) in a dark flank-lit tone; the twig part's normals lean out
  along the flank (straight-up normals took the whole sky and the twigs read cream); reduced (mid-range) domes are 0.8 x twigs at 2 x width in a mid tone;
  a wood-only bare model (a scan with no leaf cards) grows twigs from its upper limbs (it stood as a snag). Objects.zip +6 % per piece.
- Woods colour: the woods keep 75 % of the rust, brown and bare stands (`WOODS_REMAP` 25); manifest data (t9): yellow/gold/copper/brown/umber leaf `sat` 0.68, grades x1.06 and warmed, copper weight x3, umber +1.
- Distant canopy: a broadleaf over `DISTANT_REACH` 32 m from the road is a crossed card on a slope: crown start 0.08 (not 0.5/0.3), spread x1.25, never the forest-photo
  models (long bare bole, small cap: the pale flat-capped lollipops in rows across valleys), and it takes the manifest's dark twin (`shade` 0.75, leaning ochre x1.05/1/0.88)
  which is now the distant canopy's only; near stands take the lit entries. Textures.zip +2-12 % per piece, card triangles unchanged.
- Woods stems: a filler broadleaf from `TALL_FILL` 14 m takes the high-crown stem models (the video's beech stands are straight grey stems); a conifer from `WALL_CONIFER` 15 m among woods neighbours is never redrawn as a broadleaf (the dark spruce wall). A stand conifer (the wall rule) starts its crown at `WALL_START` 0.02 (dark to the ground, no bare trunk or roots) and rolls no larch; a conifer-stand wall the LiDAR leaves thin is built as stage `tree_adds`.
- Lane hedges: a hedge row within `LANE_REACH` 8 m of the paved edge turns wild from 1.2 m (leaf-off LiDAR undershoots lane hedges), keeps a 1.8-3.2 m
  body (1.6 x LiDAR) under small crowns every 6-11 m. Drawn only (collision and driveline identical, +0.1 % triangles). Masses the LiDAR does not hold at all
  (3400 right, 6600 left) need `overgrown` stage entries, not a rule.
  Over the whole stage (all classes 1-12 m, 2-25 m out, 25 m stations) where the cloud holds a tall mass the build draws about as
  much (cloud cell cover 0.28, drawn 0.34; 27 of 470 stations lack more than half); class 1 tall returns are the villages' houses (all
  inside OSM footprints), not vegetation. The masses the cloud lacks (3540-3650, 6640-6810 and 13010-13110 right) are stage `hedges`
  entries (`bake/edits/pass5.json`), and the edge broadleaves at 9020-9030 right (conifer wall in the video, conifers behind in the
  data) are `tree_edits` to conifer. P26's street (12500-12700): the data holds no walls (PICC `MUA` 26 m, OSM none; the enclosure is
  the barns, which the LiDAR places 6-8 m off the road) and few hedges (PICC `HAI` 479 m, OSM 93 m within 30 m); the video's russet
  front hedge, left hedge at 12850 and tall right mass at 12550 are `hedges` entries (`bake/edits/pass6.json`). The 3950 barn is
  real (OSM footprint, LiDAR class 1 from 3985 at 7.6 m left); the video shows its end behind an evergreen mass, an entry in front
  of it.
## Structures

- Buildings (`--buildings`): OSM ways and single-outer relations within `--building-reach` (cached
  `<cache>/osm/buildings_<E>_<N>.json`, retried on 502). Roofs from class 1 returns: `z = top - k|d - c|` per axis of the least
  rectangle, gabled when the residual is under 0.6 of flat (slope 0.12-1.6); sparse returns use OSM `height`/`building:levels`/
  `roof:shape`, else 3 or 5.2 m. Feet 0.5 m under the bare ground. `osm+lidar` adds class-1 clusters beyond 3 m of footprints
  (sheds, bale stacks); a gabled 40-350 m² cluster is a house. Shed = OSM shed/barn/farm/stable/garage tags or `yes` under 20 or
  over 350 m²; house = house tags or `yes` 20-350. Collide within 30 m (ground id). Dropped against the paved edge
  (`cli::paved_half`; the nominal width dropped real houses); hand-styled ones never; the log lists drops. One palette texture, a
  mesh per 128 m cell, LOD 1500 m; trees within 1.5 m of a footprint dropped.
- Look: layer photos (`rustic_stone_wall_02`, `red_brick_03`, `roof_slates_02`, `corrugated_iron`, surf slots, derived
  `stone_schist`, `metal_cladding`); house roofs slate (`worn::slate_grey`, neutral to cool), terracotta only where the ortho is
  red; shed roofs fibre cement (`CEMENT_COLUMN` 0), walls six claddings with a 3.6 x 3.2 m `GATE`; `STONE_GAIN` 0.6, `RENDER_GAIN`
  0.9; pale stone surrounds, frames white/grey/brown by hash; houses within 150 m get windows every 3 m per 2.8 m floor, glazing
  bars, lintels, a door, 0.3 m eaves, a chimney; `tm\buildings2` for render and boarded walls. The sunlit ortho gives no usable
  wall colour; its roof mean read teal and navy.
- Rural house height (video: 1-2 storey cottages, roofs dominate): the LiDAR roof stays where it is (a house on a bank has a taller downhill
  wall), but windows go in at most `MAX_ROWS` 2 rows counted from the footprint's mean ground (the extra height down-slope is a plinth, not
  storeys) with `BLANK_BAY` 15 % of the upper windows left out; returns over the fitted roof (`LIFTED` 1 m: crowns, chimneys) are dropped and the
  roof fitted again; an untagged house's default wall is `DEFAULT_WALL` 5.0 m over its mean ground (was 5.2 over the highest). Hand-added houses
  take `eave` over the highest ground: a 3200 white house at 8 m read 4 floors, 6 m reads 2. Windows start at the mean ground only where the wall
  above it is at least `PLINTH_WALL` 4 m (else at the local ground: no road-facing wall without windows). A house's gabled roof fitted at a pitch
  over `PITCH_KEEP` 0.3 goes to `PITCH_HOUSE` 0.9 (42 degrees, `steepen`) with the ridge kept and the eave following (never under `EAVE_FLOOR` 3 m over the
  highest ground); sheds and hand-styled houses keep theirs. Stage ground and LiDAR ground agree at the hand-added 3200 house: it stands 5-10 m over the road.
- `--building-detail` (drawn only): facade styles from tag, size, roof and ortho (schist, stone with surrounds, brick, render with
  shutters, slate-hung, boarded barns, clad sheds), velux, dormers, bargeboards, chimney pots, steps, base course, gutters,
  downpipes, ridge capping, apron with gravel fringe, window reveals, per-house and per-facade tones (`wear::Tones` from swatch
  176; 148 of them, two a swatch to 249, a track maker layout: a full palette gives the nearest tone, and a 0.35 km piece fills
  it, so the hand colours take the first tones, one exact undrifted tone each: Theux 14, Chevron at most 32
  ), rain streaks, north-slope moss, worn paint (`buildings/worn.rs`, `SOFT_HIGHLIGHTS`). Detail swatches at 250-255 keep the
  default palette byte-identical.
- Barriers: OSM `barrier=wall|retaining_wall|city_wall|fence|hedge|guard_rail` within 120 m (`barriers_<E>_<N>.json`); `osm+picc`
  adds PICC `CTR`/`MUA` within 30 m, drawn only, ids negative (OSM's shrub drop is not applied: PICC fences run in hedges). Walls
  tile stone (`bwalls`, coping, piers every 8 m, gate pillars, height wander, lean, `STONE_TONES`, missing capstones); a wall's
  height is its coping's top (body 0.1 m under it, at least 0.2 m; piers 0.08 over: set at 0.9 it drew to 1.0-1.08); fences
  stakes every 5 m, 4.5 cm radius x a girth of 0.75-1.45, leaning 1.5-6.5°, a thin stick in 0.4 of the spans (`STICKS`; 5 cm
  posts read as pegs, review notes Theux 2213 and 4042), `FENCE_POST_COLOUR` 0.15/0.135/0.12, two dark wires (0.55, 1.0 m) as 8 mm ribbons (3 cm read as white
  rails), no post within `FENCE_OFF` 0.5 m of the strip (surveyed fences on the fitted road zigzagged). Walls, rails and posts
  within 15 m collide, wires never. Shrubs within 2.5 m of an OSM wall or fence dropped; hedge ways add a shrub every 1.2 m.
- Hand lists (route m, converted to the fitted arc by `cli::hand_lists_to_arc`; a piece converts on its own line): guard rails
  `{"guardrails":[{from,to,side,yellow}]}` (LiDAR cannot see them: the beam is lost in class-0 grass; Chevron 5.66-5.795 right
  yellow, 8.492-8.527 left grey; `YELLOW_RAIL_COLOUR`), 1.2 m outside the strip, posts every 4 m, beam 0.55-0.85 m; pasture fences
  `{"fences":[{from,to,side,posts}]}` (15 runs read off thumbnails, low confidence), posts every 3.5 m, none within 6 m of a stub.
  Hand and pasture fences leave no post on a track or a surveyed drive either (within its half width + 1 m), and a run of
  `STUB_POSTS` 2 posts or fewer cut off by a gap is left out (`barriers::pasture_with`): the hand paddock fence at Theux
  1240 m ran on across the track's mouth, then a lone panel of rails stood beside it (the user's note 44: "remove this board").
  The grey rails' beam is a folded W profile (`RAIL_PROFILE`: two crowns 8 cm proud, 4 faces) and the posts straight steel
  sections, both on the atlas's steel crop graded (`barriers::grade_rail_texture`) to albedo 38 (beam) and 29 (posts), keeping
  `RAIL_VARIATION` 0.4 of the photo's variation (at 0.85 the streaks drew a weathered plank): a face
  in the sun draws at about 3.7 times its albedo and clips at 194/210/225 (88 and 60 both drew a white plank, a probe at 10
  drew 37), one out of the sun at a tenth of that, so the beam's faces are lit mostly from above (`RAIL_FOLD_LIGHT` 0.5 of
  their own normal: lit by it alone the beam was black with one white stripe). Chevron route 13550, 13360: mid-grey beams.
  A rail's stations take the ground's height averaged over 3 stations (6 m) either way (`barriers::grade`, symmetric: a slope
  keeps its heights) and the posts reach `RAIL_FOOT` 0.5 m under it: on each station's own ground the beam waved with every
  bump of the verge (Chevron route 7660).
- Duplicate fence rows (`barriers::dedupe_fences`, pure over the lines, in the generator): the hand list reads the video's
  fence while OSM and PICC re-survey it, and the PICC fetch saves its pages' overlap twice (790 of 2153 CTR paths exact
  duplicates, 106 of 260 MUA likewise, out of scope). Where two fences run parallel (undirected headings within 20 degrees)
  within 4 m for 10 m or more, the lower source's overlapping stretch goes (hand > OSM > PICC; nearer the road within one
  source), cut a metre past each end of the overlap; crossings, T junctions and continuations are kept, and a stretch on
  top of a kept one (5 cm or less throughout) goes whatever its length. Whole stage: hand-OSM 0 m, hand-PICC ~1150 m over
  29 pairs, OSM-PICC ~110 m, PICC-PICC ~500 m (all separations checked against the video: single fences, no real doubles).
  Survey fences never collide and hand lines are never clipped (nothing outranks them), so collision is byte-identical;
  drawn-only.
- Poles (`poles`, `lines`): class 15 is only the HV line (one pylon at route 0.9 km); low-voltage poles are 2-10 class 0 returns
  up a 0.3 m column, wires never in the cloud. Pole = ≥ 2 class 0/1 returns within 0.75 m spanning 1.5 m, top ≥ 5.5 m, ≤ 3 other
  non-ground returns above 2.5 m within 3 m, ≤ 2 class 1 within 5 m; drawn top + 0.3, ≥ 7.5 m. `--picc` adds unmatched PICC poles
  with a non-vegetation return ≥ 4 m within 1.5 m (111 -> 157); `--picc-bare M` all at M m (339). `poles::link`: shortest first,
  spans ≤ `poles::MAX_SPAN` 90 m (a longer span needs `span` on both poles in `poles-picc.json`, optional, m), two neighbours, no
  turn over 100°. Wood radius 0.07 m (0.22 at the foot, `UTILITY_POLE_COLOUR` [0.20 0.18 0.16]), one in four concrete (a pole's
  optional `concrete` bool overrides the hash; concrete poles are square, tapered 0.2 to 0.11 m radius, pale `CONCRETE_TONES`
  0.34, with a galvanised steel cross-arm: `lines.rs`), insulators, three 0.016 m wires a span (sag span²/1800, ≤ 3 m), lean
  0.5-2°; HV wires 12 cm; a pole's optional `bundle` hangs one twisted low-voltage cable 0.45 m under its top, no cross-arm (a
  span to a three-wire pole gathers its wires there). Poles within 15 m of the driveline collide. Thin wires dash in a still
  frame (no MSAA).
  `poles --osm-power` (with `--cache DIR`): OSM `power=line|minor_line` ways and `power=pole|tower` nodes (Overpass, kept as
  `osm/power_*.json`); a pole within 6 m of a mapped way runs medium voltage (concrete, three wires, 11 m bare), every other pole
  low voltage (concrete, one cable, 9 m bare); medium-voltage spans follow the ways' order, low-voltage ones link along the road
  same side first (`poles::link_sided`), crossing only where no same-side neighbour continues. Mapped pole nodes on the ways with
  no PICC pole within 5 m join at 11 m; a surveyed pole on a returns column keeps the column. `Set` carries its `spans`; the build
  draws those (dropping spans to poles it removes) and links only without them.
  Chevron: `spa-chevron-poles/own/poles-v2.json` (342 poles, 265 spans: 327 of 333 PICC POT in the corridor stand, 11 OSM pole
  nodes added; 36 medium-voltage, 306 low-voltage). LiDAR holds no low-voltage spans (0 returns on all 102 checked), so the video
  sets them: poles 20-23 (route 1.1-1.4 km, 118-142 m spans, concrete, moved 6 m off the road); `bake/poles-picc-concrete.json`
  makes every pole concrete and bundles all but the medium-voltage 20-23 (video: pale concrete poles, one cable). The right-hand
  MV line 4066-4600 and P03's line at 1600-1700 run joined in stage data (stored spans and 150 m allowances on both ends, the
  hook the generator already reads: no OSM way there and the gaps run 94-131 m, past the 90 m the generator spans; the video shows
  the three wires crossing direct). The line's continuation past s1500 and the s5684-5970 run's interleaved low-voltage poles
  follow the generator's rules (not verified).
- Props (`--props osm|FILE`): OSM furniture within 40 m (`city_limit` boards with two dark name bars, give way, stop, benches);
  a FILE stands it too, and stage.json's `"props": "osm"` is the furniture alone (`stage-new.sh` writes it: a new stage has it
  from its first build);
  hand arrays `chevrons` `{s, turn}`, `signs` `{s, side, off, kind warning|diamond|round|rect, plate white|blue|yellow, symbol
  bend|bar|none, code?}`, `markers` `{from, to, side, spacing, off}`, `lamps`, `logs` `{len}`, `bales` `{count, layout
  row|pyramid, wrap}`. Flat colours, stepped out ≥ 1 m off the strip (up to 8 settle steps: one left posts at 1.1-1.9 m and the
  autopilot hit one); posts, poles, logs and bale boxes within 15 m collide. Lamp heads on LiDAR poles with 4+ buildings within 35
  m. Chevron is sparse: chevrons only at about 7.86, 8.48, 9.7 km, nothing at the ANTI-CUT spots, one wrapped-bale stack at 1.73
  km.
- The `soil` dirt kind is not set by `road-look-auto.py` any more (8 Dec 2026): on every lane under trees its aprons drew as
  dark jagged slabs along both edges from the seat (Theux 1835 against the video; user: "those dirty road verges look bad",
  "all of it is still bad"), and ran across every junction. Without it the asphalt meets the grass. Judge roads from the
  driver's view beside the video (`pairs`), not from aerial shots. A dirtier road belongs in the road's texture.
- Junctions from the survey (user, 8 Dec 2026: "we should just have a realistic map, use satelite data"): PICC layer 20's
  lines (all but `PPI`, `picc::paved_borders`) are walls on a 0.25 m mask 24 m about each mouth; the ground flooded from the
  stage line's cells, within 9 m of either road (16 m on a second try: the square at Theux 4805), is the junction's asphalt
  when under 8 % of its outline is open (`sideroads::Paved`, marching squares at 0.5 m, drawn and colliding, grain along the
  side road); such a mouth has no flare. Theux: 16 of 30 mouths. A way with under 40 % of its first points on that ground is
  not drawn.
- The road going on (`Stub::follows`): the way the line ran on for 50 m, or (`straight_on`: OSM cuts ways at junctions) the
  side road within 25° of the line's heading 25 m before or after a turn of 35° or more. It takes the stage road's width,
  material and markings there (`STUB_PAINT` 150 m), and the stage's paint stops at the mouth (Theux 330, 1850, 3690: before,
  the lane's look and no lines, "we are taking the side roads").
- The through road is the continuous one (user, 8 Dec 2026: "when the track takes a side road, it often just looks like the
  main road, but it isn't"): the stage ribbon curves through the junction in one piece, so the road going on read as a
  branch. A `follows` road is laid over the stage ribbon (`settle` on the drawn ribbon's grid) from `LEAD` 20 m before the
  followed point (45 m before the mouth: nearer, the strip already opens into the mouth and the lines stepped 1.5 m, Theux
  3682), from the paved strip's middle and at its width there, straight to its first point; no clip, no sunk start. The
  stage's paint stops there and the through road's own runs on. Left: a 0.3 m step of the lines and a tone seam at the
  takeover (Theux 3665).
- A through road's rows start at the line's height where they start (45 m back along the stage road), not the mouth's: on a
  slope the first row found no ground within 1.5 m and the road was silently not drawn (Theux 1740 and 1860 m, 10 %: the lane
  running straight on at the hairpin; the user, 8 Dec 2026: "where is the road going straight?"). Over the stage ribbon its
  triangles are split in sixteen with each new vertex on the surface (`sideroads::refine`): metre rows of five columns lay
  as flat facets over the bend's twisted surface and `settle` raised them up to 0.3 m, slabs on the junction. Those
  vertices lie `LAY` 6 mm over the stage ribbon (they floated 2-6 cm over it at a crossfall of their own, Theux 1856 m;
  probe: 31 mm against the ribbon's 24 at the line). A junction's paved ground is drawn with smooth normals
  (`sideroads::shade`; straight up it was lit as level on a 10 % bank).
- A junction's whole paved cells fold along the ground's own diagonal ((1, 0) to (0, 1), `Paved::triangles`): folded the
  other way each crossed a crease and `settle` lifted it (Theux 1850 m piece: drawn over collision mean 1.7 -> 1.5 cm).
- Where a side road's ribbon reaches onto its junction's paved ground, its corners there go `PAD_UNDER` under that ground,
  so the ground's outline is the seam: over it the ribbon ended in a stair of whole triangles a step over the ground
  (Theux 1846-1850 m, a dark jagged seam across the junction from the seat).
- Verge tufts and trees stand on no other road's surface (`Network::on`; a weed stood on the junction's asphalt at Theux
  3998 m), and the made-up understorey and infill keep their crowns off it as off the stage road (a 5 m scatter shrub
  stood in a track's mouth at 3996 m: `SCATTER_CLEAR` counted from the stage road only).
- A side road's bed (`roadbed::Bed`) runs `LENGTH` 45 m past the stage road's edge, not from its first point: a through
  road starts 45 m back along the stage road and its bed ended a few metres past the edge.
- Open at Theux 1850-1856 m (note 16): the graded junction ground (`roadbed::Square`) keeps a 7 cm rise 3-4 m left of
  the line, then falls 20 cm to 6 m; the side roads' 5-column ribbons stand up to 10 cm over the ground where they cross a
  bank's foot. Street View (1850 m, heading 60) shows a smooth fork. Did not change it: a 2 cm `CROWN`, holding the bed
  across its whole width in the relaxation, weighing `profile::level`'s samples by distance in place of arc length,
  reading each bed off the ground the earlier beds graded (OSM maps six ways at the hairpin).
- A crossing road (`Stub::crosses`, `osmroads::crossing`): another way a car drives (road or track, no driveway; the same
  way too) leaves the line within 8 m of the stub's foot on the other side and goes on from the stub within 35°. Where the
  road is as wide as the stage road there (to 0.5 m; a narrower lane ends at the edges) its ribbon starts on the other
  side, 6 m from the line, and lies over the stage road's as a through road's does, kept over the stage road inside the
  junction's paved ground; the first of two drawn roads carries it. Theux 4530 m: the lane to the farm goes on as a gravel
  track, the survey outlines a four-way crossing and the stage ran through it unbroken (the user, 8 Dec 2026: "ours is the
  one being broken up by another road passing through it"). Street View's frames there (12-27 m off the route) are taken
  from the track that joins from the west, not from the stage road.
- No verge (fringe, soil, paint) on a stage road edge that a junction's paved ground lies against (`Paved::covers` 0.6 m
  outside the edge): the mouth's mute covers a few metres, and round a hairpin the fringe ran on as a dark seam.
- OSM furniture is moved off side roads (`osmroads::beside`, to `props::CLEARANCE` from the strip): a sign is a node of its
  way, and the village board at Theux 1860 m stood in the middle of the lane.
- Did not work at Theux 1860 m (taken out): grading the side road's bed from the terrain before the stage road's levelling,
  tying it to the strip's edge height for 4 m, and carrying the band's offset from the terrain (0.2 m at the apex: the
  re-mesher smooths each column along the road) into the ground about the mouth. None changed the view; the seam seen was
  the stage ribbon's fringe on the junction ground. Left there: the levelled terrain's ridge outside the apex under the
  junction ground at the hedge's foot (`profile::level` carries the bank of the leg before the bend round it).
- Main roads (`roadfit::mains_out`): stations on the look's centre-line arcs take the survey's first edge outside each fitted
  edge (to 14 m): the fit reaches 8 m and caps at 9, a two-lane road with hard strips came out one lane wide (Theux 3515-3707,
  888 stations). Edge lines sit 1.5 m in from 9 m of width.
- Junction grounds graded (`roadbed`): the terrain is levelled across the stage road only, so a side road climbed the step at
  its edge (Theux 1850: +0.6 m then -0.9 m within 4 m; not the verge cut, checked with `--verge-cut off`). `Bed`: straight
  from the strip's edge to the terrain's 9 m mean 12 m out, that mean to 45 m, level across the road + 0.5 m, 2.5 m feather.
  `Square`: the surveyed ground between strip and bed relaxed to the mean of its neighbours. Both in `with_cut`, so every
  part of the build stands on them. No verge band across a mouth (`verge::mute`). The LiDAR verge cut stops where a
  square holds the ground (`with_cut`, `1 - Square::share`): it dug the surveyed ditches back into the levelled ground,
  dunes across the junction at Theux 1850 m (gone with `--verge-cut off`; the square's relaxation, SOR 1.85, changed nothing).
- No tree on a junction's asphalt (8 Dec 2026): placements on a surveyed junction ground (`roadbed::Square::paved`) are
  dropped with those on the side roads (a broadleaf stood in the square at Theux route 4800 m).
- A junction's paved ground (`sideroads::Paved`): its texture is the road's middle fifth, between the wheel tracks, folded every 1 m along the
  ground's own grid (`ACROSS`: a fold inside a triangle smears the grain into streaks; with 0.4 of it folded over at 8 m the grain lay 2.5 times as wide as long and the ground read as slabs of dark cobbles, Theux route 4012 and
  4810 m). Over it the side road's ribbon is not drawn (`Paved::covers`), and across a mouth or beside a
  gutter the stage road's edge takes its texture 0.14 of the width inside the rim (`build::FLUSH`): the ribbons' soil
  rims and fading edges lay across every junction as seams between slabs (route 3835 m). Did not work: the barriers'
  lines as extra borders of the paved ground (the flood runs round a hedge's end; the hedge at route 3845 m stood on the
  surveyed asphalt and was moved).
- A section's hand-set dirt lies over a side road's mouth too: an apron of the nearest hand apron's kind and amount along
  the side road's first 11 m (`build`, after the stubs; the user, Theux 4.0 km: "the dirtyness should cover the whole
  joint part").
- A track or drive beside the road with under 1.8 m of ground between (`tracks::SLIVER`) reaches the paved edge: a
  drive forking off at a shallow angle ran on behind a sliver of grass (route 1239 m). A track starts a metre inside the
  paved edge (`tracks::INSIDE`), at the point its way crosses that line: from the way's first point past it (a metre
  apart, 0.5 m in) it started up to half a metre outside the edge, and with the road texture's fade a strip of the
  photo's grass lay between the lane and the drive (route 1242 m, the user's note 44; joined in the piece's top view).
  Each side of a track's mouth has a corner (`tracks::corners`): the ground between its edge and the road's out to an
  arc of 3 m radius tangent to both (arms to 12 m at a shallow fork), drawn as the track's stone fading out over its
  last 0.6 m (the aerial photo's gravel triangle at the fork, route 1246 m). With a road look a gravel track or drive
  is drawn with the unpaved lane's own material in open light (`look::Look::unpaved_key`, the road texture's length along
  it): the tracks' own strip of the same photo drew as a darker, coarser slab beside the stage's gravel lane. Without a
  look the strip is lit 0.75, 0.6 grey (were 0.5, 0.75).
- No edge soil across a gutter or a mouth (`verge::painted`) nor on a ground triangle with a side over 3.5 m (a slab of
  soil on a junction's levelled ground, route 4810 m).
- Crossfall eased (`profile::eased`, `FALL`): the lane keeps the terrain's crossfall to 1.5 %, 0.1 of what is over it, 2.5 %
  at most (at 3 %, 0.3, 6 % and at 2 %, 0.15, 3.5 % route 3955 m still read as tilted, the user 9 Dec), so on a hillside it is cut into the bank and filled on the valley side (Theux route 3955 m read 7 %, to 14 % near it;
  the user, 8 Dec 2026: "shouldn't be this angled, it should be a bit cut into the right bank").
- Pasture tufts spread (`meadow::PASTURE`, `PASTURE_DRIFT`): a few tall tufts everywhere (fine share 0.93) and the tussock
  patches (0.72) drifting in over half the field, in place of all fine sward with a tenth of the field at 0.45 behind a hard
  edge (the user, 8 Dec 2026, Theux 1.12 km: "patches of placed grass, they should be more spread throughout fields"). The
  roadside's hand-set short stretches stay fine sward.
- Drives meet the asphalt: the tracks, their corners and the survey's drives are ways of the road network (`network`),
  so across their mouths the edge is open; a green band lay between every drive and the road (the user, 8 Dec 2026,
  Theux 4.87 km: "driveways don't all connect well"; in the piece of 10 Dec the drives and yards reach the asphalt on
  both sides, 448 of the 802 edge stations open).
- The stage's own way is no track (`tracks::BESIDE`): a run that stays within 4 m of the paved edge is not drawn; where
  the way the stage follows lies off the paved strip it drew as slabs of gravel along the road (Theux route 1176 m and 1249 m).
- Woods' herb layer wider (`meadow::WOOD_HERBS` 0.2 / 0.3, `HERB_REACH` 20 m; was crown cover 0.5, patches 0.42, 8 m): the
  floor beside the lane read as bare litter where Street View is green to the trunks (Theux route 1365, 2045, 3050 m; the
  user, 7 and 8 Dec 2026: "more ground cover"). Frame time of the wider layer not measured. Theux's hand verge `none` on
  2032-2078 removed for the same notes.
- Soil along the paved edge (8 Dec 2026; the user, Theux 1.93 and 2.02 km: "should be like dirty verges", "more natural
  verges, sand covering the edges of the tarmac"; Street View, route 1920 and 2025 m: a band of soil 0.2-0.8 m wide with
  grass through it, soil over the tarmac's outer decimetres, no outline). Three parts on one noise (`verge::soil_reach`,
  0.12 to 0.8 m in stretches of some metres): the ground's corners take the plough material's share to 1.6 x the reach
  (`build::EDGE_SOIL`; under crowns 1.3 m throughout, beside a mown side 0.6 of it), broken by clumps of the side's own
  ground; the GPU sward's texels beside the strip are bare where the reach is over 0.4 m (`meadow::SOIL_BARE`) and thin
  out from a crown cover of 0.1 (`EDGE_SHADED`); the road texture's edge moves in by 2.5 to 18.5 % of the width in tongues
  ragged at two scales (`roadwear::WASH`; at 1.2 to 11 % the asphalt still ended in a straight line from the seat, route
  2030 m, 9 Dec; at 3 to 23 % with one scale the tongues were round lobes bitten out of the edge, route 1927 m) so the ground's soil lies over the tarmac, its rim soil lighter (`roadwear::SOIL`), the edge's
  darkening halved. With `--ground-material` the near picture only tints the ground (power 0.1): soil painted into the
  picture alone (`verge::paint`) hardly shows, the material shares are what draws.
- The soil's tone (Theux route 1367, 1927, 2189 m from Street View's camera, `--enhance all,grass` as the review player
  draws): the band drew at luma 145, R/G 1.17, against the road's 110-135 and the grass's 134, an orange outline along
  every edge; Street View's soil is 0.45-0.85 of its road and near grey. False colours on a piece showed two layers: the
  road texture's own edge soil (a colour of its own, lighter than the asphalt) and the ground's plough material, which
  the pack grades to the meadow's lightness while the renderer darkens only the green ground (`FIELD_LOOK`). Now the
  road's edge soil is a film of the asphalt's own brightness in a warm hue (`roadwear::SOIL_HUE`), nearly absent in
  stretches of a few widths (`edge`'s `present`: a band all along is an outline, dark or light), and the plough material
  keeps 0.55 of its chroma at 0.78 of its brightness (`detail::SOIL_LOOK`; ploughed fields too). At 0.75 under a picture
  soil of (45, 41, 35) the band was a dark slate line. The shoulder ribbon was not in view there.
- The shoulder strip under crowns is lit 1 + 0.4 x the section's litter (`road::shoulder_texture`; it tapers out under
  closed cover, so it shows in thin woods): at 1.4 it drew twice as light as its soil, a pale kerb along the lane at
  Theux 1345-1390 m once that lane was dark. Hand look there (`road-look.json`, the user's note 11, "should be more rugged
  looking"; the video has a dark earth track with grass to its edges, Street View a grey gravelly lane): broken asphalt
  under `soil` dirt 0.5 on both sides, tint (0.86, 0.8, 0.72), crown 0.08, relief 1.5. Before it drew as pale clean
  concrete. Beside Street View from 2.5 m up: `mud` 0.5 and `gravel` 0.6 both drew a smooth tan path (their film hides
  the cracks); `soil` at its first colour (0.105, 0.09, 0.066) a black outline either side, at 0.8 a band 0.35 m wide.
  The soil kind is now (0.17, 0.14, 0.10) (`roaddirt::texture`).
- At a mouth or a junction's paved ground the road texture's edge is flush (`build::FLUSH`, the verge stations' `paint`
  off): every ribbon column outside 0.2 of the width takes that u. Only the chamfer's foot took it (0.14) while the
  asphalt's own edge column kept its u, so with a pavement the soil stayed on the strip: a tan line 0.3 m wide between
  the stage road and the junction's asphalt on both sides (Theux route 3837 m, the user's note 33 "weird joining of road
  parts here"; gone in the piece's view beside Street View). Not past the ribbon's half-edge column (about 0.25): at
  0.36, the edge soil's whole reach, those columns took one u too and drew the texture as bars along the road (route
  4790-4805 m); mirrored about 0.2 the triangles across it folded the texture into streaks across the road. The pale
  kerb along the junction's edge at s 4795-4812 (route 4816-4833) was Theux's hand gutter running through the mouths
  (`road-look.json`, now route 4790-4815; Street View m4820 and the aerial put the kerb on the main road's south edge).
  There the stage road's section draws tan and the junction's ground grey, a straight seam between (Street View: one
  grey asphalt); the two materials differ by the user's 8 Dec rule (`Look::side_key`). The paved ground counts from
  0.2 m outside the edge. A
  chamfer's foot takes 0.03 more than the edge (`FLUSH_FOOT`): on one u with it the chamfer drew a single texture column,
  a comb of bars along the edge (Theux route 4019 m, close view).
- Junction grounds (`sideroads::Paved`) stand on one 0.5 m lattice, their texture lies by the ground's own coordinates
  (between the wheel tracks, u 0.32-0.68), and a cell an earlier junction's ground covers is not drawn again. Two side
  roads 6 m apart (Theux route 4019 and 4025 m) each drew the mouth they share, at one height with each texture's own
  phase: patches of one in the other, crazy paving from the seat (the user's note 36 spot). Raising the ground from 0.3
  to 0.75 of the ribbon's lift changed nothing: it was not the terrain showing through. Under the stage road's ribbon the
  ground lies 8 mm below it (`PAD_UNDER`): settled on the cambered bend it stood through the ribbon's edge in steps.
  It takes its road's material plain (`build::PAD_VARIANT`, `road::Tune::repairs` off, no wheel tracks, no normal map):
  folded there and back every metre, each repair, pothole and wheel path's edge in the texture's middle fifth stood as
  rows of mirrored ovals or zigzags over the junction (Theux route 1850-1858 m; u held at 0.5 they went, so they were
  the fold's; moving the repairs off the middle or taking 0.45-0.55 only changed their shape).
- A side road's hand-dirt apron (`build`, after `sideroads::build`) keeps the stage's arc and starts two metres before
  the mouth: with the side road's own arc (a few metres) its texture took the light of the stage's first section, mud as
  dark as the asphalt under it, so the apron of 8 Dec never showed; its texture also fades in over its first two metres
  (Theux route 4019 m: mud now lies along the field road's first 9 m). Where the side road has a junction's ground the
  apron is `PAD_MUD` (4 m) wider each side and draped on the side roads' drawn ground, without the part over the stage
  road's ribbon (`MUD_UNDER`): drawn on the road's own line it covered a strip of the joint only (note 36).
- Side roads have verge stations of their own (`build`, from each stub's line, `verge::Edges`): the land-class strip, the
  verge paint, the leaf fall, the meadow's block and the edge soil follow their edges too, opened by the network as the
  stage road's (the user, 9 Dec: "every street that we see on the course should be modelled properly"; a lane's edge met
  the grass in a hard line).
- The road network (`network`): the stage road, the side roads, the junctions' paved ground (`sideroads::Paved`), the
  tracks with their mouths' corners and the survey's drives are one set of surfaces. A road's edge is open (no verge
  paint, no edge soil, no verge grass, no land-class band past it, `landclass::Strip`; the road texture flush,
  `build::FLUSH`; the pavement's chamfer flush, `pavement`) where 0.2 or 0.6 m past it lies another surface
  (`Network::open`); a way's stations under another surface are no edge (`Network::own`). It replaced five lists of
  exceptions to the stage road's verge (side-road mouths, junction grounds, track mouths, drive mouths, side roads' own),
  which each consumer had kept apart (the verge grass took none of the mouths' and the class strip none at all: a 0.6 m
  meadow band stood between every drive and the road). The pavement's chamfer reads a network built from the inputs
  before the stubs are drawn (`build`, the pavement), the rest the drawn one.
- The woods' herb layer and its shade count no crowns over a lawn or a yard (`build`, `meadow::Cover::shade_roadside`):
  a garden's trees are no wood. Ferns stood on a lawn and the lawn's sward thinned out under its trees (Theux route
  4800 m, the user's note 41).
- A broken lane's edge bites as a rough one's (`roadwear::BITES` 6 to 3; the user, Theux 1.53 km: "asphalt looks good, but
  the sides are too broken").
- A side road has its own class's asphalt (`look::Look::side_key`): a main road the new variant, a service way or paved
  track patched and 8 % lighter, the others plain and 7 % darker, a main road 12 % darker, never the stage section's variant, no hand tint; the road the line came along
  (`follows`) keeps the section's. With the stage section's material on every stub a junction was one sheet of asphalt
  (the user: "when the track takes a side road, it often just looks like the main road, but it isn't").
- Track and drive gravel (`tracks::textures_in`): 256 x 1024, each texel the photo's mean over its footprint (one tap drew
  coarse dark cobbles), the stones thinning out over the outer third in tongues (a cut edge read as a
  slab).
- Side roads (`osmroads::stubs`, `sideroads`): a drivable way within 12 m of the line leaving it at over 30° or gaining 10 m on it over 20 m, at each end of every stretch it runs on the road (a road the route follows and turns off goes on as a side road: Theux 3322, 3720, 4023); private ways are drawn except untagged private `service`; the first metre lies half the ribbon's lift low (the whole lift left a grass band at the join); tracks start 0.5 m inside the paved edge (`tracks::INSIDE`); hedges, walls and fences open 0.6 m either side of a drive, track or side road crossing them at over 60° (`barriers::open_at`), trees and hedge shrubs on them dropped; width from the tag,
  else the LiDAR strips beyond the mouth, else by class (secondary 6, tertiary 5, unclassified/residential 4.5, service 3.5, track
  3 m). Collision on the first 45 m (`SideRoad::solid`, road id), drawn to `DRAWN_REACH` 152 m / `DRAWN_LENGTH` 260 m, narrowing
  only where the way ends; `branches` three deep, drawn only; paved driveways 40 m. `settle` lifts vertices where the ground stood
  over the ribbon; the start reaches back ≤ 8 m and stops at the stage road's strip (`flank_reach`, `clip_start`). Mouths flare
  1.5 m over 8 m.
- Unpaved tracks (`tracks`, with `--yards osm` and `--ground-detail`): ruts with grass between or a stony strip, drawn only, 0.8 m
  past the edge to 80 m, flared 40 % at the mouth.
  The yards' tracks, drives and areas are land class zones in the picture too (`Yards::zones`: dirt bare soil, gravel a
  yard; hand patches win): with the surface id alone the painted meadow showed flat and pale where the grass keeps off them
  (Chevron route 13509, the track leaving the hairpin).
  A gravel strip's stone is graded three quarters to grey (`tracks::gravel_colour`): the pack's gravel photo is brown (mean (80,62,44))
  and drew a drive as soil where Street View has grey crushed limestone (Chevron route 3345).
  The ruts' soil is [0.39, 0.34, 0.32] of the rock photo (`tracks::textures_in`): the video's ruts at Theux s7160 are half
  the asphalt's luma and grey-brown (B/G 0.75); at [0.2, 0.17, 0.13], tuned from above, they drew as black grooves at a
  quarter of it, the mouth a trench (lk-j151 against lk-j152).
- Model props (`propmodel`, `propindex`): `gltf::Gltf::scene` flattens TRS/matrix hierarchies, GLB, embedded and PNG maps,
  `baseColorFactor`, `COLOR_0`. Prop frame x right, y forward, z up, lowest point 0; `yaw` compass degrees of the front; feet 5 cm
  under the mean ground; box collider for `collides` models within 15 m off the strip. Index `--props-index`, `$RBR_PROPS_INDEX`,
  else `<--tree-models>/../props-index.json`; ids `<source>/<asset>[/<sub>]`; `SOURCES` allowlists `polyhaven` and 8 Sketchfab
  models (log pile, stump, square bales, delineator, concrete barrier, milestone, rail and pole atlases); Kenney and OpenGameArt
  skipped by decision (cartoon). Sign faces: 8 PD Belgian faces (A1a, A1b, A3, A51, B1, B5, B9, C43_70).

## Edits

`rbr_stage_edits::Edits`, written by the viewer's serve `edit` command; `--edits` repeats or names a folder, merged in file-name order with a
warning per pair of entries two files address (the last file wins a field). Positions are map metres (e, n); the physics frame is
(e - origin[0], n - origin[1]). Generated objects are addressed by class and position (building 4 m, inside a footprint first, or
OSM way `osm`; tree or shrub 1.5 m); no match prints `edits: ... matched nothing`. Without `--edits` the build is byte-identical.

- `props` (`exact: true`: stand at (e, n), settled, warned within 0.5 m of the strip; sign, chevron, marker, lamp, logs, bales,
  bench, bollard, post_box, waste_basket, `model`; `yaw` = compass heading the front faces); `remove` discs (trees and shrubs of
  every source, grass by centre, generated props; `what` with `fences`, `walls` or `guardrails` cuts lines, `edits::clip_line`).
- `remove_osm`: `{"remove_osm": [1319859333]}` drops the OSM hedge ways of these ids with the shrubs standing for
  them: their fill and the plain LiDAR shrubs within 1.6 m of the line (`barriers::drop_hedges`, after the fill and before
  the PICC rows). Understorey, ground cover, hand rows and a PICC line on the same hedge stay. Use it instead of rows of
  `remove` discs, which cut hand hedges too (finding 306); the build logs `edits: N of M named OSM hedge ways dropped`.
- Version 2 (a v1 file reads as v2): `building_edits`/`building_adds` (`to`, `yaw`, `size [w, d]`, `remove`, `eave` or `storeys`,
  `pitch`, `roof` slate|terracotta|fibre_cement|metal, `walls` stone|render|brick|cladding, `colour`; adds 10 x 8 m, 2 storeys,
  slate, 35°, stone), `tree_edits`/`tree_adds` (kind, `species` text, `height`, `crown`, `to`, `remove`; `tree_edits` `leaves` full, half or bare, every `tree_adds` tree full), `hedges` (line, height,
  width, trimmed), `patches` (gravel|dirt|lawn|pasture; gravel 17 and dirt 133 also set the surface id within 40 m), `fences`
  (wood_post_wire, concrete_post_wire, mesh, picket, post_rail: square posts 2.5 m apart and three boards to `height`, tape: white plastic posts 4.5 m apart at most 1.05 m and two white tapes at 0.55 and 0.95 m in `PROP_WHITE`, bars: round galvanised posts 3 m apart and five tubes from 0.25 m to `height` in `STEEL_COLOUR`, `hbars`), `poles` (line, wood|concrete|none, height 8, wires, lamp: `props::hand_lamps` puts the pole lamp's head on each, no houses needed; `poles::with_hand` merges them into the poles set: replace within `ANCHOR_NEAR` keeping spans, add after the surveyed, `none` removes within 3 m; a file without spans stores `link` of the surveyed plus the hand spans, so a surveyed pole the build drops leaves its gap unbridged), `walls` (drystone, mortared_stone, concrete, rendered), `covers`, `trims`, `parapets` (e, n within 30 m of a deck point names the bridge; `left`/`right` stone|railing|none as driven, the deck line runs the route's way; railing: `deck::RAILS` 0.35/0.68/1.0 m, 0.03 m tubes, 0.08 m posts every 2 rows (~2 m), 0.1 m in from the edge, flat `railing<rrggbb>` material, default `RAILING_GREEN` #3f6b4a; it keeps the stone parapet's collision faces, `none` has none; unmatched entries warn, one log line lists the changed bridges), `model_tints` (`id`, `tint` [r, g, b] 0-1.5: `propmodel::tint` multiplies the texture of that model's pieces once, so every instance, placed or substituted, takes it; no match logs `matched nothing`).
  Order: additions, entries' removals, overrides, then discs over all of it. Viewer tools exist for fences, walls, covers,
  patches.
- Rally furniture (`rally`). Fences `rally_tape` (stakes every 5 m) and `net` (every 2.5 m) are not drawn by the build: their runs of
  stakes (a stake on the paved strip breaks a run) go to the stage's `track-1_M.fnc` (`rally::fnc`, `rbr_btb_writer::fnc`), which the
  renderer draws as cloth that a drive tears: tape as retail fence type 0, post type 4, `fence_tile02` (red and white diagonal); net
  type 2, post 5, `fence_tile01` (orange); posts `mb_fencestolpe`; feet in stage axes (e - origin, ground, n - origin), each post's box
  to the next one's top (1.1 m), colour 0xffd4d4d4. Every retail `.fnc` (86) writes back byte for byte. The net has not been checked
  in a render. `rbr_btb::stage::prepare` copies it into the prepared folder in place of map 41's (`OWN_FENCES`; no other BTB folder
  carries one), so the game draws it and physics loads it (`load_fence`): cloth that reads the car and never pushes it
  (notes/physics.md "Scenery"). The tape (type 0, `g_fenceTypes` flag 1) tears at a column stretched past 0.2 m, as the
  retail tapes (track-10_O's group 0,4,0,1); the net (type 2, flag 0, as Liptakov's seven 2,5,1,0 groups) does not tear
  but its posts break loose past 0.5 m and the line falls: neither is a wall.
  `FenceType::RallyTape`/`Net` are the only type change.
  Everything else is a `model` prop whose id starts `rally/`, drawn by the build alone (`edits::kind` maps it to
  `props::Kind::Rally`, `edits::models` skips it): no props index entry, no file, no preview. Ids and JSON
  `{"kind": "model", "id": "rally/crowd_20", "e": .., "n": .., "yaw": FACING}`:
  `crowd_N` (1-200 people; footprint N x 0.5 m across `yaw`, the point at its front middle, up to 3 m deep behind it, one row
  for 5, about three for 60; clumps of 2-5 with gaps, each figure on its own ground, turned within 40 degrees; figures move
  1 m behind a rally tape or net within 3 m and are left out within 0.8 m of the paved strip), `marshal[_yellow][_pair]`
  (orange or yellow vest, one or two 1-1.4 m apart), `arrow_left|right|straight[_orange]` and `caution[_orange]` (0.6 x 0.4 m
  yellow or orange board on a 1.3 m stake, black arrow or "!", about 40 tris), `anticut_board` (1.0 x 0.5 m, red diagonal bands
  on white, two 0.75 m stakes), `anticut_post` (1 m, four red and white bands), `water_barrier_red|white` (1.0 x 0.45 x 0.8 m)
  and `bale_square` (2.4 x 1.2 x 0.9 m straw), `anticut_beacon` (upright 0.25 x 1.0 m panel striped both sides on a black foot:
  the Jevoumont boards, Theux s6967-6978, video t745). Round straw bales are `bales` with `wrap: straw`; concrete barriers the
  index's Poly Haven models. People, boards and posts never collide; water barriers and square bales take a box within 15 m.
  People: procedural figures of 80-140 triangles in one `rpeople` palette strip (`rally::PALETTE`): heights 1.55-1.9 m, one in
  twelve a child, varied builds and poses (arms down, in pockets, crossed, raising a phone; one in fourteen seated on a folding
  chair), bare heads, hoods, beanies and caps, muted jackets with one in seven bright. They read as people at 15-30 m and as
  mannequins at 3 m; tape, net, boards and barriers read at 30 m. No CC0 photo cut-outs of modern people exist that we found;
  Quaternius' Universal Base Characters are CC0 only in the 2025 zip and about 13k tris each (the upgrade if these read as
  mannequins).
  People's drawing is one place: `rally::people` turns a crowd, marshal or photographer entry into spots (position,
  facing, look). With `--rally-people figures` (stage.json `options.rally_people`; default `mesh` draws everyone, no
  file) marshals, `photographer` and crowds of up to 5 (`FIGURES_MAX`) go to the stage's `crowd.json` for the renderer's
  animated figures instead of being drawn; bigger crowds are always drawn as `rpeople`. `crowd.json` is a JSON array, one
  person a line: `{"kind": "spectator|marshal|photographer", "at": [x, y, z], "yaw": 271.5}`, `at` the feet in stage axes
  (m east of the origin, ground height, m north of it), `yaw` the compass heading it faces (degrees clockwise from north,
  as the edits' yaw, turned toward the road where the entry faces it). The renderer does not read it yet (main's hook in
  `characters::load`). A build without either file's content removes the file an earlier build left.
  Wrapped bales (not straw) carry two band seams, rings in the end faces' tone (48 tris a bale), for the chicanes; a row's
  bales stand on end (lying they read as rollers; review note Theux 864), a pyramid's lie. No START/FINISH/STOP banners: a board with lettering needs text drawing
  the props do not have. The stages' placement files (stage data, made by `gen_rally.py`) put the survey's tapes as `rally_tape`, its
  crowds, marshals and arrows as `rally/` ids facing the road, the chicane bales wrapped white and the Jevoumont boards as beacons.
  Place boards and crowds by the verge (the survey's laterals), not a fixed offset: hedges stand 1.5-2 m off the paved edge on
  Theux 6.5-7.0 and a fixed 4.5 m or more stood inside them.
- Rally props' pictures (`rallyart`, drawn in code, 256 px, no files): straw (`straw_round` stalks round the bale under
  a faint net, `straw_end` rolled layers, `straw_square` with two blue twines, `straw_cut`), the time control boards
  (`board(Face, warning)`: start flag swallow-tailed, since a plain rectangle in the red disc read as no entry; chequered
  finish; STOP; the zone's end; yellow disc at the zone's beginning, red at the control, as the onboard video's own
  symbols) and `banner(word)`. Shapes in `strawbale` (round: 16 sides, worn rim, two bulges, sags flat where it lies;
  square: rounded long edges); straw bales are `props::textured` pieces, wrapped bales keep the flat palette on the
  same shape unless the props index holds ReRBR's own wrapped bales: `scripts/track-maker/bale-wrapped.py` (Blender,
  `blender -b --factory-startup -P ... -- OUT_DIR [--preview]`) writes `bale_wrapped_{white,green,black}[_lying]`
  GLBs (1.25 x 1.2 m, soft shouldered film, crinkles and layer ridges in the shape, a mud line; 2640 triangles, CC0)
  for `~/rerbr-tracks/assets/rerbr/` (indexed under source `rerbr`; `mat7/rerbr` links there). With all six indexed
  `props::bales` puts them in `Drawn::models` (scale 0.96 to the 1.2 m layout, a pyramid's upper rows `lift`ed, ones
  on end turned by place) and keeps its own colliders (`propmodel::Placed::collides` false). The 16-sided code bale
  read as a faceted drum (user, 14 Dec); the hand data's anti-cut bales went from straw to white wrap the same day. `props::weather` leans a prop's pictures with it (a board's upright face let its leaning back show
  through). New ids: `rally/tc_start|tc_finish|tc_stop[_warning]`, `tc_zone_end`, `banner_start|finish`, `gazebo`.
  Figures: corner normals out of each limb's ring (leaning along a taper), heads in three bands of eight, one in nine
  standing spectators under an umbrella (about 150 triangles a figure). References: Spa Rally 2023 photos (wet
  November, dark jackets, hoods, umbrellas, tape tied across farm openings, slim red and white posts on a white foot).
- `--rally-furniture auto` (stage.json `options.rally_furniture`; `rallyauto`): joins the edits before they are applied.
  Every side road (not a branch, over 6 m) is closed `CLOSE_AT` 14 m in by a two-point `rally_tape` 1 m past each edge;
  a lane gets a marshal (a pair on a third) at the tape's end, 60 % of lanes and 25 % of tracks a crowd of 2 to 14
  behind it, by the mouth's hash; a mouth with the edits' own rally prop or tape within `HAND_NEAR` 30 m is left to
  them. A two-point rally tape up to `barriers::RALLY_SPAN` 9 m is one span, a stake at each end wherever they stand
  (stakes on a side road's asphalt were dropped and the tape with them). Start: `tc_start` both sides at the line,
  `tc_zone_end` 50 m on, tapes both sides from 20 m before to 25 m after, `gazebo`, `marshal_pair` and `banner_start`
  on the right, `crowd_18` on the left. Finish: `tc_finish_warning` 100 m before, `tc_finish` at the line, a tape and
  `crowd_12` on the left, `tc_stop` with a tent and marshals `STOP_AFTER` 150 m on (nearer where the road ends). Boards
  stand `BOARD_OFF` 0.7 m and tapes `TAPE_OFF` 1.6 m outside the paved edge: at 1.3 and 2.2 m Theux's finish boards
  and crowd stood inside its hedges. The rule does not know the hedges, trees or buildings, so the draw keeps
  figures out of them (`props::Context::blocked`: a shrub over 0.6 m to its crown, 0.6 m about a trunk, a footprint
  with 0.4 m): a figure tries `rally::STEPS` along its facing, towards the road first, and is left out where none is
  free; a tent (its middle and corners) moves up to 10 m along the road to stand free and off the asphalt, or is not drawn. Boards and banners are not checked (open). `--rally-ends both|start|finish|none` says which ends of the cut are the stage's (`stage.py`
  passes it for a piece). Look and pairs tools count `s` from the driveline's first point, the margin before the
  start line (200 m on the Spa stages); the fitted line is shorter than the route, so the finish stands at the
  margin plus the report's `length` (Theux s9514, Chevron s14410), not at `to`. Also placed: `start_lights` (five
  lamps on a tripod) at the line on the left, `tc_radio` (the blue flash board) 12 m before it on the right, a
  `timing_beam` (yellow box on a tripod) each side of the finish, 0.4 m off the asphalt.
  On the road at the start: `arch_N` (a black inflatable arch with chamfered corners after Spa Rally's, N dm between its legs,
  the paved width + 1.8 m) 3 m before the line, a `feather_flag` either side of it, a `starter` at the car's door 0.9 m off the asphalt (he is not moved behind tapes), the tent 0.9 m off
  the asphalt in a gap of the right tape. `--rally-art DIR` (stage.json `options.rally_art`) takes the pictures from `DIR`: `arch.png`
  (4:1, the beam), `flag.png` (1:4, the feather flags), `banner.png` (4:1, the cloth banners), else drawn ones; the Spa stages use the
  organiser's logo from `~/rerbr-tracks/spa26-art`, kept out of git.
  Watched corners (`rallyauto::corners`, 14 Dec): where the line turns `TURN_MIN` 50 deg over 30 m (a radius under
  about 35 m), the sharpest first, 300 m apart and 120 m clear of the start and finish: three `bale_square` on the
  outside from the apex, a tape 3 m off the inside edge over +-15 m with a crowd of 6-19, a marshal and on half a
  photographer behind it, and 2-4 `car`s 9 m behind the tape (well out on the outside of a hairpin too tight to hold
  them). A corner whose inside is already furnished (20 m) keeps its bales only; on Theux 10 corners got bales, 2 a
  crowd (the rest are the hand edits' or the junctions'). A square bale in a hedge, house or against a trunk is left
  out, and `cli` drops a corner bale within 1.3 m of a side road, a junction's surveyed paved ground
  (`sideroads::Paved::covers`) or a yard (Theux 4815, Chevron 1280: bales stood on the mouth). `car` (`parkedcar`): a 4.2 x 1.8 x 1.5 m hatchback in flat colours (paint by place), on the ground's slope
  (none over 0.2 along or 0.15 across), moved back up to 6 m and 0.6 m across to stand free of hedges, houses,
  trunks, the paved strip and the cars already parked (`props::Drawn::parked`; two cars slid onto one spot showed as
  a white car with blue stripes), else left out; no wear lean; collides within 15 m of the road. Also parked: 1-3
  along each watched lane past its tape (`PARK_FROM` 8 m, every 6 m, 1.1 m off its edge), the marshals' car at the stop.
  Watched stretches (`rallyauto::stretches`, after the Spa Rally woods photos: lines of people behind a tape on the
  banks): every `STRETCH_EVERY` 800 m with no rally furniture within 200 m, a 50 m tape 3 m off the edge with 3-5
  groups of 6-19, a marshal and 2-4 `car`s 9 m behind the tape, on the inside of the bend over 80 m (a side by hash on a straight). Computed in `cli`
  after the hedges and shrubs are placed: a side where a shrub of 1.3 m or more cuts the view from the road out to
  4.5 m at over a quarter of the places every 5 m is not used, the other side tried, else the place is skipped (v1
  without it stood people behind 2 m hedges, Theux s9190). Theux: 5 stretches. Where their crowds stand (footprint and
  0.8 m round, `rallyauto::trodden`) the seeded undergrowth and shrubs under 1 m are taken away; groups were 2-4 of
  3-11 at first, too thin to read from the road (Chevron s4590, s8390). Every crowd treads (the start's, the
  junctions', the hand edits' too): Theux 475 to 504 people drawn, Chevron 895 to 919. The flying finish's crowd and
  tape (`rallyauto::finish_watch`, with the stretches) take the first of 6 m and 35 m before the line, 25 m past it and
  65 m before, left then right, whose verge no hedge screens; none where all are. Theux's finish runs between hedges:
  its crowd stands 25 m past the line on the open left (s9540). The trodden ground also takes the verge tufts and
  strips (counted with the edits' drops) and the GPU grass's cover (`meadow::Cover::block_where`): people stood
  knee-deep in it (Chevron s6350, Theux s7345; feet on show after).
- A tree entry's `species` reaches the tree set's pick (`trees::Species`, `TreeSet::place`): the first species word (birch,
  beech, oak, ash, maple, poplar; willow and alder as birch, hornbeam as beech, sycamore and hazel as maple) keeps the
  manifest's models with that word in their folder or node, in the season's state or else one with less leaf, never more (an ash the
  manifest has in leaf only stood in summer leaf in November, Theux 8.1 km: such a tree takes the unnamed pick); a
  species no model carries falls back to the kind's pick. It was dropped before: named birches drew as oaks (Theux 0.4 km).
- A hand `tree_adds` broadleaf of `BIG_TREE` 9 m or more outside a wood (not fill, under `WOOD_NEIGHBOURS`) draws by the
  solitary rule (`TreeSet::place`: full, broadest model, outside its stand's mix); smaller ones and those in a wood keep
  the position's leaf-state roll. The 20 m hand oak at Theux s4489 rolled bare, and its species' broadest bare model in
  the green stand is a claw-rooted scan (a survey tree there would roll the same). A remove disc that takes a hand
  add logs `edits: a remove disc takes the hand-added ...` (`edits::drop_trees`).
- Gravel and dirt `patches` are a drawn cover (`edits::patch_cover`): 0.5 m cells 6 cm over the drawn surface (the collision
  grid's, not the bare LiDAR ground: the band by the road is remeshed and a cover on the bare ground sank under it), their
  corners on the paved strip moved out to 5 cm of its edge by `Roadside::probe` (the line's nearest point scalloped the edge
  0.5 m), no GPU grass on them. Cells a polygon's edge crosses are kept, their outside corners moved to the outline's
  nearest point and from there -0.1 to +0.25 m out by the corner (`edits::RAGGED`): whole cells drew the edge as a
  saw-tooth (Chevron s3547-3567 left). The edge is irregular, not soft: the cover material has no alpha (a soft edge needs
  one). Their picture is the land-class pack's `yard` photo with its `grade`: a pack with a tan yard
  draws pale sand (Chevron 3.45 km against Street View's mid-grey chippings; pack g2: Ground032 graded 0.32, 0.322, 0.335).
- Wall tones against the video (Chevron 8.6 km): the brick swatch is 90, 68, 58 (106, 60, 50 was a saturated red, R/G 1.7; Street View's
  is 1.3) and `walls: brick` takes a hand `colour` like render and cladding (a `colour` without `walls` tints the building's own brick,
  render or shed cladding, stone untouched: `buildings::styled`). Hand colours are the seen colour (sampled from the video or Street
  View) and enter the palette at `SEEN_ALBEDO` 0.5: raw, #5a4330 drew a pale tan shed [169,139,116], halved [85,70,61] (Chevron
  s12920 L); the built-in walls are at `STONE_GAIN` 0.6, so the default brick is #3f241e. A hand `concrete` wall is 0.43, 0.43, 0.41
  (the posts' 0.66 drew it near white).
- A hand edit's terracotta roof (`buildings::TERRACOTTA`) is 64, 43, 37: a roof draws at about twice its swatch (the video's sunlit
  tiles are 164, 102, 88 at Theux 6.3 km; 158, 82, 58 drew bright orange). The photo-classed red roofs take the tint row.
- Lawn and pasture `patches` with the land-class photos (`--ground-class`): the ground's own class, not a cover. The patch sets the class
  (`Map::zones`), its corners take no litter, woods' grass or verge look (`build::write` `hand_grass`), and its sward grows under the
  crowns too (a flat-coloured cover of 0.5 m cells lay 3 cm over the ground: staircase edges, the ground poking through, no tufts).
  Gravel and dirt patches stay covers on their class's photo.
- Chevron's local files: `bake/edits/` (`hedges.json` trims, `cover.json`, `props-models.json` empty), `bake/props-full.json`,
  `bake/guardrails-chevron.json`, `bake/fences-chevron.json`, `bake/gutters-chevron.json`, `bake/road-look.json`.
- Editor map: `--objects FILE` dumps every placed object after all filters (13-18 MB/km). Over the socket of
  `viewer STAGE/track-1_M --serve SOCK --headless [--edit FILE]` (`scripts/track-maker/editor.py` starts and drives it):
  `map` (a north-up orthographic PNG with layers, plus a JSON sidecar of the pixel transform), `objects` (what stands where,
  with the edits format's addressing), `where` (s to e, n and back), and with `--edit` `edit` (add, move, set, remove, undo,
  redo, save: one `Doc` with its undo, the file written only by `save`). The editing window and the review mode were removed
  (7 Dec 2026; `--edit` without `--serve` is an error). Renderer hook `render_offscreen_ortho`. Backdrops (socket `"backdrop"`,
  editor.py `--backdrop`): stage, the cached ortho (`cache/ortho`), a baked LiDAR picture (`rbr-track-maker lidar-map --route R
  --from KM --to KM --lidar DIR --cache DIR`, 666 tiles in 99 s for Chevron, into `cache/lidar-map`), plain; the OSM `osm`
  layer (highways, buildings, barriers, land use, furniture) from `cache/osm`. The project folder is `--map-data DIR`, else
  `tm-build.json`'s `source`.
- Model preview (`viewer/edit/preview.rs` + `preview.wgsl`): with `--edit` and `--props-index FILE` (the index
  `props-index` writes), the placed `model` props draw as their real glTF in a serve `shot`, occluded by the scene's depth;
  an id the index lacks, or a file that fails to load, draws nothing. The matrices reuse the bake's frame and seating plus
  its bbox centring (`model_matrix_shifted`), so the preview is what the build draws. One forward pass after the scene (own
  pipeline, per-primitive textures, sRGB-direct fixed sun, cut-out discard); hooks only: `Renderer::depth_view` (+`DEPTH_FORMAT`
  public) and the `shot` overlay closure. The footing probes start from height 0 (the editor knows no camera). The window
  does not draw them (no window editor any more).

## Lighting, grade and brightness

- Sunlit pass (user, 6 Dec: "a clearer sky more matching the reference pictures"): the stages name their own sky, hour and
  date (`[ReRbrAir]` `clouds=dimpled`, `clock=09:30`, `day=290`; the video's sun stands 19-20 deg up at compass 110-135 by its
  frames, so October morning, and lights nearly every spot) with `sun_stops=0.75`, `sky_tint=0.3`, `exposure=1.04` and the
  dimpled grade. On 57 video pairs ours / video luma is road 0.87 (open 0.90, wooded 0.78), verge 1.10, field 0.86, crowns
  1.17, conifers 1.12, hedges 1.10, walls 0.85, sky 0.98 (the heavy 14:00 November grade: road 0.95, crowns 0.98, sky 0.93).
  `clear` draws the sky at chroma 0.39 (pale, no cumulus); a grade's sky boost (x2.5) reaches 0.35 and turns the walls b -9.
- Road look under the low sun: `finish.normal` 1.0 draws cobbles; 0.25 with `sheen` 0.3 and `surface.grain` 0.2 drew
  smooth asphalt under the 6 Dec sky (road luma spread at Chevron s5114 10.9 -> 4.0, s5601 24.5 -> 11.6; luma 93 -> 95,
  video 103), but under the stage's own dimpled 09:30 sky it reads as cobbles 0.2-0.4 m across within 10 m of the car
  (Chevron route 4.9-5.0 km; the map's own grain is 1-3 cm, the shading clusters it). 0.1 is fine asphalt: near-road luma
  spread 13.5 (0.25), 8.5 (0.1), 7.8 (0.05), 7.4 (none), mean unchanged (Chevron s4940, 11 Dec).
- The ground's blue cast is shade lit only by the sky: cloud shadows under `partly` (road b -4.6 at 14:00), long tree
  shadows under `dimpled` at 09:30 (road b -4.4). `sky_tint` 0.3 greys that light (dimpled road b -4.4 -> +2.0); a white
  balance in the LUT instead turns the sunlit spots yellow. The renderer exposes a fully sunlit view `post::SUN_EXPOSURE` 1.5 stops down x the sunlit share of the ground in view, so sun read darker than cloud
  (`dimpled` all classes ~0.8 of the video; `sun_stops` 0.75 +15 %).
- Reference (Spa Rally 2026): Street View for brightness (diffuse light like ours), the onboard video as the ceiling (sunlit,
  auto-exposed: its p95 and sky are the sun's). Class means on pairs at the same s (shots `--clouds heavy --clock 14:00 --enhance
  all,grass`), the before shot's masks for both builds, the video's bands from its own horizon, its dashboard cut at y 0.80.
  On 55 piece pairs ours / Street View: non-sky 0.92, road 0.88, verge 0.99 (open 0.92), field 0.99, sky 1.02; ground / sky
  0.57; hedges 71, crowns 54 (video 48). Over the video in the open: non-sky 1.18, road 1.11 (the video's road is backlit,
  Street View's 129).
- These ratios are the pre-merge viewer's. With main merged (its overcast exposure half a stop down), Theux s 1133/2428/5667/7610
  `--clouds heavy` mean luma fell 5-11 levels and `--clouds partly` rose 2-6; the ratios above are not re-measured on it.
- Grade: `scripts/track-maker/grade-lut.py` writes the dimpled-sky autumn LUT (greens turned 10 deg, greens' chroma 0.75 at luma 0.2-0.3 rising to 0.95 over 0.45, yellows kept, shadows down 15-25 %, mids up ~15 %, highlights as the November grade); the overcast November LUT is `spa26-grade-november-3.png`.
- Verge and pasture grass (GPU grass, `meadow.rs`): with the meadow material the tall tufts (rank and verge kinds) keep
  `MATERIAL_KEEP.0` 0.8 of their chroma, the fine sward (pasture, mown) `.1` 0.65; tall tufts' dry blades lean `DRY_SHARE.0` 0.75
  to straw, their green blades `TALL_GREEN` 0.3 to the olive, the sward's `SWARD_GREEN` 0.6 to the fresh green, and the dry
  pieces are drawn more often (`section` chances). The dry pixels aim at the video's R/G (1.03-1.05) and Street View's B/G
  0.45-0.57 (seed heads' tan 132-146, 120-130, 62-72, dead brown 108, 92, 52; they were grey-pink): Chevron 5-6.5 piece B/G
  0.63-0.67. The near pasture is mostly the ground material: the sward's keeps move its chroma little. The material's own
  grade is green (R/G 0.63); the render before the grade is olive (R/G 0.97), so the grade's green keep is the lever, not the
  pack. The verge cards' colours (`grass.rs`) and `meadow::KEEP` (without materials) changed nothing on these stages.
- Warm classes: leaf litter `litter::LITTER` [1.12, 0.95, 0.7], `ORANGE` [1.22, 0.92, 0.6] and `detail::CHROMA_LITTER` keep 0.6
  (both only without `--ground-material`; with it the floor is the woods' litter material, which keeps `detail::LITTER_KEEP`
  0.55 of its chroma); Street View's wet litter is 130, 125, 89 (R/G 1.04, Chevron 8.05 km). Brick in `WALLS` is 90, 68, 58 (the
  Chevron 8.6 km house R/G 1.28, Street View's 1.30). Red tiles draw `TINTS` [1.27, 0.91, 0.8] but are still matched in the
  photo by the old red (`PHOTO_TINTS`); `TERRACOTTA` 64, 43, 37. The road reads R 6-7 over G and B (mauve) against Street
  View's neutral asphalt (128, 128, 125); `ROAD_KEEP` 0.35 made it bluer, not neutral (the asphalt photo's own cast).
- Saturation: the renderer adds post vibrance (+25 % below saturation 0.35, `post.wgsl`) on top of the ortho grade, class tints,
  grass atlas and tint map, tree-set grades and `sat`, the road tint; all are pulled with luminance-preserving keeps
  (`ortho::KEEP`, `OLIVE_KEEP`, `meadow::KEEP`, `ROAD_KEEP`, `desat-tree-set.py`). `air.saturation` scales sky and road too.
- November understorey grades (tree-set t12): `shrub` (shrub_02, the pale round bush) olive-brown [0.40,0.34,0.17] sat 0.6; `fern`
  rust [0.45,0.28,0.13]; bracken, bramble and scrub russet-olive ([0.52,0.36,0.19], [0.50,0.40,0.24], [0.45,0.40,0.22]), as in the
  video's Spa woods. The pale hedge masses at 11750 and 12150-12200 are not `hedge` tree-set entries (grading them changed nothing).
- `[ReRbrAir]` keys (`build::Air`, `options.air`): `exposure`, `saturation`, `sun_tint`, `grade` (32 x 256 RGBA LUT stored
  last in Textures.zip), `sun_stops`, `sky_tint`, and the stage's own `clouds` (a `--clouds` word), `clock` (HH:MM, local
  solar) and `day` (of the year: a BTB stage otherwise lies at day 110, April), which `--clouds` and `--clock` override.
  Under overcast `aerosol`, `fog_color` and `mist` do nothing (`skylight::sky_uniform` uses them only on clear days; overcast uses `GREY_AIR`).
- Weather: a BTB stage uses map 41's rows by `track.ini` `weather_good`/`weather_bad` (else `41M_crisp_clear`, `notes/btb.md`);
  the build writes `weather_good=41O_M_norain_lightcloud` (drawn without `--clouds` like `broken`). The sky a player gets by
  default is the stage's `[ReRbrAir] clouds` (rbr-btb and the viewer, 6 Dec), else the row's.
- Dead ends: matching the video's luma (video-tuned grades, `LIGHT` 2.6, road gains 0.09-0.16, the `air` LUT with saturation 0.9:
  crushed shadows, dark road and woods); a flat B x0.75 or ramped stage LUT (yellows the sky; small, stage-tuned).

## Reference video

- The organiser's onboard drive-through (720p, 1070 s), local only. `scripts/video-frames.py` extracts frames by distance;
  ANTI-CUT icons (1.4, 3.0, 3.5, 4.8, 7.5, 7.8 km) are in its `markings.json`; the car stands until about 25 s. Camera 1.2-1.27 m
  over the ground, 15.4-16.5° up, lens RADIAL f 679, k1 -0.205, k2 0.036 (HFOV ~100° raw, 86.6° undistorted); horizon y 520-555 of
  720.
- Alignment (`scripts/video-align.py`): camera yaw (phase correlation of the central horizon window) matched to the driveline's
  heading by a Viterbi over time and distance, landmarks as soft anchors; `--hand FILE` (second, s, sigma), `--holdout FILE`,
  `--bias M` (landmarks read the free path ~13 m ahead), `--where BIN STAGE`, tube 800/800. Use `alignment-dl.json` (converted by
  `where --alignment`), never alignment.json's route metres as s (up to 45 m short). About ±5-8 m at held-out landmarks, ±30 m in
  forests and 0-2 km; lags 30-40 m at 8.2-8.8 km. Rebuild command: `reference/README.md` (local).
- Alignment dead ends (do not repeat): ground flow (windscreen marks); skyline against the LiDAR horizon (a `dsm` dump); PICC pole columns (spacing ambiguity); forest strips by eye; `--search M` gradient correlation in video-compare (flat peaks: our trees are not the real ones). Structure from motion (`scripts/video-sfm.py`, `video-pose.py`, venv `~/rerbr-tracks/tools/align-venv` with pycolmap 4.2.1, torch ROCm and `TORCH_ROCM_AOTRITON_ENABLE_EXPERIMENTAL=1`, LightGlue): incremental mapping in 60 s chunks at 10 fps registers every frame but loses up to 2.5x scale per chunk on forward motion, so only 6 s windows fit (along ±5-10 m): no gain over the Viterbi alignment. Also failed: GLOMAP (scale collapses 100x+); OPENCV_FISHEYE (same drift; rolling shutter, which COLMAP cannot model, is the suspect); road-plane and road-motion scale; LiDAR ICP of the SfM cloud (cost flat within 1 m / 1°); 2D density fingerprint against LiDAR non-ground; edge metrics (PICC "Voirie - Bord" are property lines, woods have edges everywhere); Depth Anything V2 metric (scale 0.24-0.83 per frame). Not tried: sky/canopy line against LiDAR first returns, rolling-shutter-aware SfM. Work data `reference/align4-work/` (local).
- `bash -c 'source scripts/dev-env.sh; python3 -I scripts/video-compare.py TM_chevron REFERENCE/alignment-dl.json'`: the viewer's
  fixed `--camera` (x, up, north) at each s, eye 1.2 m over the driveline, heading and slope plus 16.5° up, HFOV 100, under the
  video frame (rows 0-647; banner from 648); `--viewer-arg=--enhance --viewer-arg=all` for clouds. Frames always come from the
  video through the given alignment. Piece sheets use the full driveline's pose (`--camera-stage`, translated by the tm-build.json
  origins); judge a piece sheet only against a sweep sheet with the same `dNNNNN`.
- Pose-matched pairs (`scripts/video-match.py`, align venv python, viewer under `heavy 6G`): `pair TRACK S...` (video with region
  outlines | render, 50 % blend, blink GIF, JSON), `sheet`, `score TRACK --every 50` (JSON per spot and region), `diff A B`
  (`--confident`: road/sky poses only), `ground` once (`reference/match-ground.npz`). S is the full stage's s; pieces work. Pose:
  undistorted frame, start from alignment-dl.json (eye 1.24 m, mount yaw +1.8, pitch +15.0, roll +0.7 by rotating the render), then a
  coordinate search through serve `camera` at 640x360 (along ±12 m, lateral ±2, yaw ±3, pitch ±1.5) on sky IoU + road IoU (video
  road colour-grown; ours the PICC fit's edges on the LiDAR ground) - edge chamfer. Quality `road`/`sky`/`weak` (+`bound`); weak keeps
  the start's along; a ±24 m wide search replaces the ±12 m pose only if not weak, 0.03+ better and not at its bound (it locked on a
  woods silhouette at 2829). Cache `reference/match-poses.json`: compare builds on the same cached poses (`--refine` moves region
  numbers by up to 0.2). Regions: road, verge 0-2/2-6 m, bank, sky, canopy; luma, `rel` (over frame luma), R/G, B/G, saturation;
  score and diff use `rel`, never absolute luma; diagnostics only, not a target (see Rules).
  The colour finder leaks on grey fields and dark verges. Baseline v29: `analysis/match/score-v29.json` (271 spots:
  road 83, sky 131, weak 57; 40 min fresh, 4 min cached); median |video - render| rel 0.09-0.11 on road, verges and bank, sky 0.25,
  canopy 0.18. Along offsets: median |a| 10 m, p90 18 m, per-km medians +1 to +12 m, but neighbours 50 m apart differ by up to 40 m,
  so only the trend measures alignment-dl.json's error (a smoothness prior across spots is the next step).
- `scripts/track-maker/sweep-score.py` (numpy + PIL): non-sky luma and saturation, sky luma, hue and gradient TV, the ±2.8 m road
  corridor colour; `--against OLD` writes `deltas.csv`, flags regressions over +0.05. Local `scripts/sweep.sh` runs it.
- Inventory (local `inventory/`, `inventory.json`, `catalogue.md`): 316 spots `{route_m, stage_d,
  video_t, frame, render, setting, verge_left/right, render_summary, objects: [{type, subtype, form?, state?, side, ahead_m,
  lateral_m, e, n, pos: "est", count?, length_m?, height_m?, status ok|missing|wrong|extra, note}]}`, read by eye.
- Content facts: paved strip 4.5-5 m with a worn dark middle and pale edges; uniform fine mid-dark tarmac, dirt at mouths, damp
  under canopy; broadleaves ~50 % full (40 % olive, 40 % yellow, 20 % orange-brown), 10 % half, 40 % bare, woods yellower; leaf
  litter on wooded cut banks; hedges 1-3 m, garden hedges 1-1.5 m cut; exposed rock only in the 9.65-11.3 km gorge; overcast, no
  shadows.
- Finding causes: hide one material's objects (`Visible=0` in a copied `objectlist.ini`: `tm\gn`, `tm\r0`, `tm\d`...), grade each
  tree-set role a flat probe colour, or toggle one option a build.
- Review player (`scripts/track-maker/review/`, Spa pack folders, proof of concept): `spa26-review` serves a page with our
  stage | Street View | the onboard on the video's clock (each pane on or off), notes saved at the video's second with
  driveline s and route metre into `spa26-KEY/review-notes.json`. The stage pane is live: one headless viewer started on
  demand through the slot, a frame a request at the playhead (11-24 fps on new ground and about 40 on seen ground at
  960x540 on Theux, 8 and 37 on Chevron), A/D/W/S look around, always the installed build, reloaded after a rebuild.
  Street View: `spa26-review-sv` lists every panorama (free metadata every 5 m, one image each looking along the
  route). The viewer's part: `shot` to a `.rgb` path writes raw RGB rows (the PNG was most of a small shot), and
  `"keep": true` renders the next frame of a moving camera (`Renderer::next_still`: exposure metered, no blur from the
  step, histories and cascades carried on) in place of a first frame. Needs the machine's `heavy`, `spa26-slot` and
  `spa26-streetview` (`SPA26_TOOLS`, not in the repository).

## Build speed

- Memo (`memo.rs`, `CACHE/fast-v2/`, `NAME-INPUTS-SOURCES.bin`): road long textures and normal maps, hedge prototypes; the key
  holds the source text of the modules the step runs (`include_str!`): a step using another module needs it added.
  `RBR_TM_NO_MEMO=1`.
- Parallel (rayon, results in order; `RAYON_NUM_THREADS`): tree-set entries, hedge prototypes, near ground pictures, far-tree
  tiles, the road's long textures and normal maps (one per level and wear, banked in the variants' order: a piece's 153 s
  to 35 s with the memo cold, the files the same bytes), `place_rows`, the near band pass, the terrain lattice of `ground_triangles` (sampled before the cells ask), the
  land-class tiles and `class_corners` (once per triangle, read by the tallies and the meshes), the verge cut's returns
  (`Ditch::new`: the terrain only under those that count), the unpaved tracks. LiDAR tiles decode once per process
  (≤ 10 kept), in the background for builds of ≤ 8 tiles, each on every thread (`las` `laz-parallel`, 500 000 points at a
  time: 4x a tile) on a pool of their own (`lidar::DECODERS`): decoded on the global pool inside the tile's lock, a
  thread waiting on its own chunks took up a task wanting the same tile and the build hung.
- The road's cloud (`paved::Cloud`, `roadfit::load`) holds the returns `paved::KEPT` 40 m about the line
  (`lidar::Near`, `lidar::read_near`: tiles in parallel, a tile outside not decoded), not the route's bounding box; the
  side roads' widths read a cloud of their own, 20 m about each stub (`cli.rs`).
- Exact shortcuts for questions asked millions of times (each gives the scan's answer to the bit): the distance to a
  line or to its samples by runs of 32 with a circle about each (`trees::Runs`, `trees::Nearest`, `build::Samples`:
  far rings, far trees, the plan line's callers in `cli.rs`); a line's box before its distance (`trees::bounds`,
  `outside`: side roads and tracks in `with_cut`'s gate and the trees' `retain`); `Roadside::within` (2 m cells) so
  `clearing::blocks` probes only a vertex that can block; `treeset`'s `once` (the ground under a model's vertices,
  asked once a point in `root_exposure` and `foot_sink`); `meadow`'s cover asks the slope only of a pixel that grows
  (rows in parallel); `sideroads::clip_start` asks the flank's reach only of a vertex behind the start.
- Measured (Chevron, 14.2 km, warm memo, 12 threads): 245 s with the parallel steps, the corridor, the shortcuts and the terrain chart (CPU 17.5 min; 1400 s at 4 threads before any of them), peak 12 GB (16.2 before the corridor), the stage's files the same every time (zip CRCs, ini, json). Piece 6.9-7.7 km 38 s.
- The terrain's lookup (`dem::Chart`, `cli.rs`'s `ground` and `far_ground`): `dem::Dem::height` is an inverse Lambert
  (an iteration: `pow`, `atan`, `sin`) and a Mercator a lookup, 45 % of the build's CPU (near the road a height is 19
  stations of two lookups, `profile::level`). The chart keeps the mosaic's pixel coordinates exact on a 64 m lattice and
  reads between the nodes by a cubic: heights within 1e-10 m of the exact ones (the driveline's by 2e-11 m).
  NOT the same files: ground normals
  and a few heights move by one `f32` step (3099 words of a 4.9 MB tile), one picture by a few bytes. A draw seeded by
  a height's bits is redrawn by such a change: the houses' blank window bays were (`shape.top.to_bits()`), now seeded
  by the house's place (`wear::place_seed`). Seed a draw by a place or an id, never by a computed height.
- What is left (profile at 340 s, before the chart): no step but the pictures is over 14 s; on one thread: `bankprops::build`, the bridges' `open`, the vista's `cells`, `tracks::select`, the tree set's `graded`, the models' PNG decoding.
- Profiling without perf (`perf_event_paranoid` 2): the build as gdb's child, a SIGINT every few seconds and
  `thread apply all bt` (binary with `debug = "line-tables-only"`); the stacks of the samples with few busy threads
  name the serial stretches.
- A change for speed keeps the stage's files the same: build a piece and the full stage before and after and compare
  (zip CRCs, ini, json). The chart is the one exception, compared entry by entry: sizes equal but the houses', bytes by `f32` steps.
- Cache keys: `VIEW`, `BAKE_VERSION`, `SHRUB_VERSION`, `TS_COMPOSE`, stamps (` flare3`, `reduced1 share0.12`). Grades, `sat`,
  `shade`, `crown` passes, `thinned`, `twighaze` and `foot_sink` run after the cache (no bump); ground pictures are not cached.

## Assets research

- Props library (local `~/rerbr-tracks/assets/CATALOGUE.md`): Poly Haven, Kenney, OpenGameArt CC0 models, 137 Wikimedia Belgian
  sign SVGs (PD). Vanilla RBR's reusable props are the 82 `(1,6)` objects of `.lbs` (`lbs::Chunk::Interactive`, texture keys
  undecoded); using them needs a decision against "no game assets".
- Crequy and Comb I: road one 512 x 4096 texture a section (ours matches); verge hand-fitted photo
  strips at 80-150 texels/m (ours: 0.5 m ortho plus luminance detail); fields bright yellow-green (G/R 1.0-1.15, B/G 0.4-0.5, luma
  ~118); grass CSP GrassFX tinted by the ground (Comb I: sprite atlases); trees card clusters of 100-300 triangles; hedges photo
  ribbons with an alpha-cut `*_dessus` top. Targets: outlines from photo alpha, never a box or ball; a card's bottom at or under
  the ground.
- Borrowing (dead end, removed): a local-only `--borrowed` set drew Comb I's and Crequy's ground photos, grass atlas and shrubs
  in place of ours; Comb's grass atlas gave real blades, its shrub sprites read mint; Crequy `haie*` ribbons have no swap point.
  What we learned is above; their assets are not ours to ship.

## Open and renderer requests

- Renderer: atlas row by class and ground tint per cover texel (partly done); the 48 clumps/m² cap to ~100; grass density fading
  to the paved edge; per-stage overcast haze strength and colour (far hills); sheen on translucent draws; BC7 alpha.
- Bridges: deck texture and green railing, water, arches. Widths over 7 m where the bench is wider than the road: check against
  PICC.
- Woods: the yellow mass (video 63 % yellow-hue foliage, ours 27 % by a crude metric), a denser sapling mid layer, a crown-masked
  pose-matched metric. Hedges: overgrown 2-4 m twiggy hedgerows (6.1-6.2 km), section seams, cap smear.
- Not done: a whole-stage build with every current option, in-game frame times, the game's own lighting.
- Snags and cream tufts: the `Bare oak (autumn)_70` entry (gravel_rally_tree_pack) in the bare role made pale thick-limbed dead snags with a twig dome; dropped in the stage's tree set. Verge straw tufts are tinted at the meadow's luma and 6 % (they were cream plumes). The other bare entries still read as sparse grey crowns at 3700/8000: not fixed.
- Lone spruces (treeset.rs `CONIFER_GROUP`): a conifer with fewer than 3 conifers in its 3x3 10 m cells (fill or placed, any density) is drawn as a broadleaf; clumps of 3+ keep their needles. Drawn-only: collision and physics identical.
- Field hedge geometry (rough hedges only: `shag` > 0): swinging tops, more and bigger face and top tufts, `SPRIGS` bare crowns over every top, a milder face calming (`ROUGH_CALM` 0.4, `LEAF_CALM` 0.3), no extra lumps (3x lumps made smooth sacks). It only slightly loosens the tops and still reads as a blocky face, not the video's loose hedgerow: a face of real twig and leaf geometry would be needed.
- Bare meadow ground (`far_field` in `shader.wgsl`, height-material ground only; `ortho::FIELD_LOOK` for the vista and far rings' pastures): where no grass cards stand over it the ground blurred to its material's mean, flat and 1.5 times brighter and bluer than the field beside it (Chevron s 7310, display values: field 81,95,50 near, bare ground 111,139,81). The green ground takes the field's look (the shader's `FIELD_LOOK` 0.60,0.66,0.42 linear: 88,111,65 on screen) from 15 to 70 m from the eye, everywhere with grass off, with mottle (4/13 m, 10 %), patches (55/190 m, 8 %) and dry patches (30 % to straw). Why: the user's drive (4 Dec 2026), past the grass "the base texture is too neon green and just looks like a green flat". The same in `thatch` (applies at the grass share, past the reach only) changed nothing on screen.
- LOD reach (`--lod-reach F`, stage option `lod_reach`, 1-3, default 1 = unchanged): multiplies the build's switch distances (near-mesh bands 100/200/300 m, the default model range 40-100 m, shrub meshes 60 m, verge tufts 80 m, strips 100 m); the renderer draws each 1.5 times further (`REACH`, rounded to 50 m) and swaps without a fade, a 128 m cell at a time. Why: the user's drive of the Spa 2026 stages (4 Dec 2026), "too much close lod changes, should happen further out". Cost not measured yet.
- Road character (road-look-auto.py): a kept road look's `character` list is the road read off the video in stretches ({from, to, any of tint, condition, dirt, litter, gain, grip}), laid over hand and generated sections alike (a generated one stays generated). Entries overlap freely: every entry over a part applies, a later one's keys over an earlier one's (the first alone won; Chevron's list gave the same file both ways). Why: on the new even base every lane looked the same; Chevron 2026's onboard has pale worn lanes, patched ones, dark ones in the woods and the new N-road. A village street's concrete strips are `--gutters` (an `edging` marking was tried on a piece and dropped for it). The generated centre line is solid on bends tighter than 150 m (heading change over 20 m chords; 20 m past each end, 50 m and more) that turn 65 degrees or more in all: against Chevron's onboard the solid bends turn 49-141 degrees and the dashed ones 13-62 (without the turn rule half of the 2.45 km that came out solid was wrong).
- Hand-set road sections (look.rs, roaddirt.rs; all optional on a `sections` entry of the road look, absent: byte for byte): `tint` [r,g,b] multiplies the road's colour (its own texture; half of it over the first and last 10 m of a run: touching sections of the same tint, dirt kind and side, or grip are one run, so no seam inside a lane; `runs` in `Section`, converted to arcs with `from`/`to`); `condition` fresh|worn|patched|rough = wear variant 0|1|2|3; `dirt` {kind mud|gravel|leaves|soil, amount 0..1, side left|right|both|centre}: aprons every 9 m (drawn only, not seen by the grip); gravel and leaves lie at the side they name and fall to a third 0.16 of the width in (`roaddirt::REACH`; with 0.45 gravel on both sides at 0.3 turned a whole lane beige, Theux 1525-1625 and 2967-3325), mud is a full-width wash with wheel bands whatever its side; soil (wet earth and leaf mould, darker than the lane) closes the edge it lies at over a ragged 5 % + 14 % x amount of the width, thinning inwards, with a broken strip down the middle from amount 0.3 (`road-look-auto.py` sets it on generated sections of 2.5 trees a station and more that are no main road or track: 0.35, 0.55 from 5; Theux 1.3-2.3 km against the video); `grip` clean|edge|damp|dirty|gravel|dirt = the road's own id, 45, 53, 85, and for an unpaved stretch of the stage road 17 (`Gravel_Fine_Shallow_Dry`) or 133 (`Dirt_Hard_Dry`; Theux 2026 runs 0.9 km on a forest track; drawn with `dirt` mud amount 1 and the mud pack until the ribbon has an unpaved texture), on the paved strip (thinning over the first and last 10 m): the only collision change.
- Mesh foliage keeps its cut-outs (treemodel.rs `with_cut`): the near and shrub meshes' atlas (`bark_atlas`) took each part's albedo only, so a model whose leaves' alpha ships apart (`<material>_alpha_*`, Poly Haven and `species-trees.py`; the colour map a JPEG) drew every leaf card as an opaque square, and a crown of thousands of them shaded itself near-black. Cut-out alpha is copied in where the albedo is opaque. With it the species-photo beech/birch/ash forest models stand in the first row as meshes (Chevron tree set t18): straight stems under a lit canopy; about +1.5 ms a frame in those woods (720p headless, 18.0 to 19.5).
- Mud on tarmac (muddetail.rs `--mud-detail DIR`: Poly Haven `brown_mud`, `brown_mud_dry`, `dirt_aerial_02`, CC0; opt-in, without it the procedural aprons build): the video's farm lanes (s 100-250, 11850-12450) are a whole-lane grey-brown coat, crumbly on the crown and edges, darker and compacted in the wheel tracks (0.8 m either side, 0.28 m half width), soil at the rims; no scattered lumps (hard lumps became 16 cm DXT squares). Each texel is a function of lane metres and route arc, and the aprons' alphas fade over their 2 m overlap as 1-(1-a)^w with weights summing to 1, so a section is one seamless strip. Bytes: dry coat 0.45/0.40/0.33, wet 0.27/0.25/0.22 (saturated browns render orange-tan under the lane's light), grain from the dry photo at 1.2 m. 176 x 528 texels per apron (2 cm).
- Road covers (look.rs `cover`: dirt aprons, damp patches) lie on the drawn ribbon (a Grid of its triangles), 1 and 1.5 cm over it, with columns every 0.5 m across: laid on the collision surface with two edge vertices, the ribbon (lifted up to 12 cm to clear bumps) covered half the lane's mud at s 100 along a jagged line.
