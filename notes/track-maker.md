# Track maker (planned)

Real-world stages as BTB stages from open data (LiDAR, orthophotos, OSM), baked and refined by hand or agent, not
procedural. Personal use: built stages are not distributed. First target: Spa Rally 2024, Chevron (route reference
only: rally-maps.com data is theirs and its page refuses automated fetches). Crate: `crates/rbr-track-maker` (not yet
created), a third front end on `rbr-btb-writer` beside `rbr-ac-tracks` and `rbr-dirt-rally`.

## Decisions (2026-11-26)

- Name `rbr-track-maker`; projects live in `RBR_TRACKS` (set in `dev.env`), never in git.
- Shared assembly (done 2026-11-26): `rbr_btb_writer::assembly` holds the mesh `Builder`, `Course` (kept stretch,
  origin), `snap_to_ground`, `collision_meshes`, `timing_keys`. DiRT uses all of them; AC uses the last three and keeps
  its own builder (tied to its tile bakes) and course setup (keeps the source arc, no ring closing). Evidence: DiRT Hell
  rallycross and Ghymno 01 route 0, AC Glava Zete (plain and `--remesh`) and Bremgarten `--circuit` byte-identical
  before and after.
- A Python step is allowed for classifiers. It only writes masks into the bake; the Rust build reads masks and runs no ML.
- Network fetching sits behind a feature or binary: the core crate has no network dependency.

## Sources (verified 2026-11-26, Chevron)

- Stage: Spa Rally 2024 SS13/SS15 Chevron, 13.67 km, start just past Chevron's square, through Chession, the Lienne
  valley and Rahier to the Xhierfomont hairpins (sparally.com, L'Avenir). Area about lon 5.72-5.79, lat 50.37-50.42
  (Nominatim). The 2025 edition is a different 14.35 km route (Oufny, Neuville, Moulin de Rahier). The exact line is
  not verified: rally-maps.com refuses automated fetches and its data is theirs.
- Terrain: SPW "Relief de la Wallonie - MNT 2021-2022", 0.5 m, ground points only, CC BY 4.0. SPW serves it only as
  GeoTIFF per province (tens of GB) or rendered MapServer images (no raw values, no WCS/ImageServer). Mapterhorn
  republishes it (source `bewallonie`, CC-BY 4.0) as Terrarium WebP PMTiles with HTTP range support: Chevron is in
  `https://download.mapterhorn.com/6-33-21.pmtiles` (z13-18). A 1 km box at z17 (0.38 m px, 6x6 tiles of 512) fetched
  in 7 s; heights 200.7-359.2 m; the hillshade shows road cuts, ditches, field edges and buildings, and a cross-section
  shows a 3-4 m road bench with its ditch about 0.35 m deep.
- Point cloud: SPW "Nuage de points LIDAR 2021-2022", LAZ, EPSG:3812, 6.8 pts/m², 500 m tiles, CC BY 4.0, own classes
  (0 unclassified incl. cars, 1 off-ground/buildings, 2 ground, 4 high vegetation, 9 water, 10 bridge, 15 power line).
  Download only as province zips (Liège 222.5 GB); the server ignores Range (a range request streams the whole file).
  Per-area: the geoportal's custom download (emailed within 48 h). Needed for intensity and canopy; not for the terrain.
- Orthophotos: SPW "Orthophotos 2023 Été", 25 cm, 27 May-25 June 2023, CC BY 4.0. `IMAGERIE/ORTHO_2023_ETE/MapServer/export`
  returns a 4000 px JPEG for a 1 km box (bboxSR 4326, imageSR 3812). Campaigns 2024, 2025 spring and summer exist too,
  licences not checked. The "dernière campagne" service is under SPW's web-service terms, not CC BY.
- OSM (Overpass, the main server gave 502, kumi mirror worked): 1262 highway ways in the area, every village named;
  6 of about 309 public-road ways carry `width`, about half lack `surface`: width comes from LiDAR and ortho.
- Route (2026-11-26): the 2024 line extracted from rally-maps' Leaflet map (DevTools, `L.Polyline.toGeoJSON`), kept
  in the project's `sources/` only. 5790 points (median 2.2 m apart), 13 597 m against the official 13.67 km. It
  passes Moulin de Rahier at 2.7 km, Rahier's edge at 3.9 km and the Xhierfomont hairpins at 8-9 km, and finishes
  north of Chession. It lies on OSM roads within 0.6 m (median), 4.4 m at most: tertiary, unclassified and secondary
  roads, about 150 m on an OSM `track`. Heights along it (DTM): 346 m start, 361 m high (5.5 km), 191 m low (8.8 km),
  272 m finish, steepest 16.9 % up (11.6 km) and 14.2 % down (1.9 km).
- Credit lines: "Service public de Wallonie (SPW) - <dataset> (<date>)", "© OpenStreetMap contributors", Mapterhorn.

## Project folder

`stage.json` (name, CRS, waypoints, bbox, sources with hashes and licences), `sources/` (LAZ, DTM, ortho, OSM),
`bake/` (regenerable route, profile, cover masks, trees), `overrides/` (hand or agent edits of the same files),
`out/` (the BTB folder via `stage::publish`). Same sources plus overrides always give the same stage. Agents edit
`overrides/` only, never `out/`.

## A new stage (2026-11-27)

A stage is a folder (Chevron: `~/rerbr-tracks/spa-chevron`, local data) with `stage.json` at its root: name (`TM_...`), title, route
file, from/to km, the optional inputs (bake files, LiDAR and PICC folders, reference video and alignment) and the build options, all
relative to the folder (`scripts/track-maker/stage.example.json` documents it). `scripts/track-maker/stage.py` turns it into the
`build` flag list (one source: `stage-build.sh` and `segment.sh` both use it); an optional input whose file is missing is left out.
Asset folders come from `RBR_POLYHAVEN` and `RBR_WOODS_DETAIL`.

- `stage-new.sh [--dry] DIR ROUTE.geojson FROM TO TM_NAME`: layout, `stage.json`, `picc-fetch.py`, then `trees` and `poles --picc` once
  `.laz` tiles are in `DIR/sources/lidar` (no LiDAR fetch tool: SPW's geoportal download, by hand). Prints what is left by hand
  (reference video and alignment, the hand lists, options).
- `stage-build.sh DIR [--piece FROM TO --name TM_piece] [--print] [flags]`: rebuilds the release binary, builds the stage or a piece
  (with `--full-stage` when the full stage is installed), logs to `DIR/logs/`. `RBR_SCOPE` is a command prefix (memory cap).
- `segment.sh FROM TO ...` takes the folder from `RBR_STAGE_DIR` (default the Chevron folder); edits files given to it replace the stage's own.
- Verified: `--print` for Chevron has the same flag set as the hand-written full build; a piece build and a `segment.sh` run work.
  `stage-new.sh` only as `--dry`. Chevron's `trees` file is a chain of variants (understorey, hedges) of the raw `trees` output, not reproduced by the script.

## Modules

`project`, `crs` (WGS84, Belgian Lambert 2008 EPSG:3812, stage frame), `lidar` (LAZ classes, intensity), `dem`
(GeoTIFF), `osm`, `ortho`, `route` (OSM routing, then snap to the LiDAR road), `profile` (width, camber, crown, verge,
ditch, smoothed height, added roughness), `terrain` (fine near the road, coarse tiles beyond), `cover` (classes to
`ReRbrLayer` materials, surface ids, grass map), `trees` (canopy height minus terrain), `buildings` (OSM footprints
plus LiDAR heights), `stage`, `check`, `fetch`, `cli`.

## State (2026-11-26)

- `crates/rbr-track-maker` (`rbr-track-maker build --route R --from KM --to KM --cache DIR`): `geo` (EPSG:3812,
  matches SPW's ArcGIS GeometryServer to 1 mm at four points across Belgium), `pmtiles` (v3 by byte range), `dem`
  (Terrarium WebP tiles cached as `<cache>/dem/<z>/<x>/<y>.webp`; the Python reference's 264.41 and 270.94 m
  reproduced), `route` (repeats and reversals dropped, plan smoothed), `profile` (the line moved onto the road bench),
  `bridge` (decks over the dips of removed bridges, measured in the point cloud), `deck` (slab and parapets), `build`, `cli`.
- Route: the rally-maps line repeats points and doubles back 1.6-3.3 m at five places in km 7.8-8.8 (turns of
  150-174°); `route::clean` drops them. Not the cause of the rough road: smoothing it changed no probe figure.
- Road: the line runs off the road bench in places (on a cut's bank), so the re-mesher's band, grown outward from
  it, stopped at the first break: band 7.3 m wide on average, 12 % of wheel samples on raw 1 m ground. `profile`
  samples the terrain across the line every 2 m (±10 m, 0.25 m), takes the flat run (cross-slope ≤ 0.12 over 1 m,
  2.5-9 m wide) nearest the tracked offset, smooths offsets and widths (median of 5, Gaussian 6 m) and moves the
  line onto it: road found at 98-99 % of stations, widths 3.1-9.0 m (9 is the cap: junctions, hairpin apexes).
- Fit on the whole stage (13.5 km): the moved line is held within 0.75 of a bend's radius on its inside (else it
  passes the centre: a 178° fold at 1.7 km, the autopilot circled there), cleaned and smoothed again; the road's
  middle within 4.5 m of the route (it lies within 4.4 m of OSM), the tracked offset returning 0.5 m a station where
  none is found, gaps past 10 m taking the route (else a junction's flat ground led it 8 m off, held 160 m through
  the 11.5 km hairpin: car off the road). Road found at 98 %.
- Bridges: the terrain is bare earth, so a bridge is a dip (3.7 m over 21 m at 2.7 km, 4.2 m over 23 m at 9.4 km;
  OSM bridge ways 916773019, 342138355). `bridge::find` raises dips over 2 m under a chord up to 30 m to the chord, the
  road's width plus 0.5 m, 1:1 sides; the 1.7 km valley (3 m, 10 % down, 8 % up over 60 m) is left alone. That
  causeway is the collision and the road's surface. Drawn (`deck`, `build`): the causeway's ground faces are opened to
  the bare valley (`Input::bare`: vertices over it by more than 2 cm), a slab (0.6 m, 10 cm under the deck) and
  parapets (0.9 m over the deck, 0.35 m thick) are added in a flat stone material; the parapets are collision too (on
  the ground surface id), so the car cannot leave the deck sideways; trees stand on the bare ground. `--lidar DIR`
  (`bridge::refine`) gives the deck its measured extent, height and width: LiDAR class 10 returns, a run of stations
  with 12+ returns per metre; Chevron's 2.7 km deck is 33 m long (detected dip: 20 m), flat at 226.91 +-3 cm, water
  (class 9, beside the deck only) 3.7 m under; 9.4 km: 31 m, flat 196.25, water 191.6 (4.6 m under). Widths 11-15 m
  by the 5th-95th percentile of the returns either side of the line: both sit at a junction (the road there is 9 m
  wide in the fit, the orthophoto shows 10-13 m of deck with verges). Ends rise from the ground at 3 % to the flat
  height. Evidence for the form: onboard video 9.4 km (2024): masonry parapet with coping on both sides, green steel
  railing along part; the cloud has no parapet returns above the road (class 10 is the whole structure), so the
  0.9 m is the video's estimate. Water is not drawn (a flat patch limited to the causeway's footprint would end
  abruptly where the real stream goes on). Wheel-track probe over the 60 m of each span, before to after (creases p99
  both tracks, steps p99 0.1 mm both): 2.7 km 0.42/0.39 to 0.45/0.47 deg, 9.4 km 0.47/0.49 to 0.50/0.49 deg.
  Whole stage with decks, shrubs and the hairpin cap: autopilot (`--car 2 --top-speed 25`) finishes in 901.4 s, both
  spans crossed 0.2 m off the line; probe creases p99 0.88/0.85 deg.
- Ground: 1 m cells within 15 m of the line, 4 m beyond (collision to 60 m, drawn to 150 m; coarse cells beside fine
  ones are fans on the fine lattice, no crack). Every ground face the band touches is settled onto it. Drawn: the
  road a ribbon of its own (a section a metre, 5 columns over the measured width, 2 cm over the collision), all else
  ground material; vista (draw-only, 150 m to 3 km) from z13 terrain in 16-32 m cells (150 k budget); far ring 2.85 km to `--vista` (default 10 000 m) from the same z13 in 64-256 m cells (100 k budget).
- Probe (`rbr-ac-tracks probe`, wheel tracks ±0.75 m), km 7.8-8.8: before the fit creases p99 29-31°, over 1°
  300-500/km, lag-1 -0.6/-0.7, steps p99 8-9 mm, stacked 6-12 %; with it 1.3°, 31-33/km, -0.11/-0.18, 0.4-0.5 mm,
  0.07-0.17 %. Converted AC stages for reference (Glava Zete, Gabiria): about 1°, 43-49/km, -0.05/-0.14, 0.2-0.4 mm,
  0-0.35 %. km 7.0-9.0: p99 1.0-1.2°, 17-29/km.
- Cells: BTB collision cells come from a kd-tree over all collision faces (`rbr_btb::col`), not from the writer's
  meshes, so splitting meshes cannot help. 1 m ground to 60 m put 63 033 corners in the hairpins' cell; 1 m only to
  15 m gives 41 391 (km 7.8-8.8) and 43 575 (km 7.0-9.0), collision 198 k -> 73 k faces.
- Drive: headless autopilot (`--btb 41 --surface tarmac`) on km 7.8-8.8 finishes in 64.83 s (71.95 s before the
  fit), 0.2-0.4 m above the driveline; widest 2.6 m off at the last hairpin (full lock). Launcher id 1321535,
  `tracks/TM_chevron_hairpins`.
- Sawtooth (lag-1 about -0.45 on the wheel tracks, km 8 excepted): the band's strips are quads whose cross-slope
  wobbles by a few mm a metre along the road in the terrain; each twisted quad folds along its diagonal and the next
  section undoes it (pairs of creases 0.3 m apart every 1.2-1.5 m, +/- 0.2°, slope back after each pair: km 3-4, a
  10 % grade; km 8, straight with a constant cross-slope, has none). The probe's lag-1 is blind to amplitude, so it
  stays at -0.4 while the twist halves. `profile::level` (after the bridges) keeps the terrain's height on the line at
  each station and takes, at offset d, the Gaussian average (sigma 8 m, 1 m steps) along the line of the terrain at d
  over that on the line, in the road's half width plus 2 m, fading out over 2 m more: the long profile (crests, dips)
  is the terrain's, the cross-section smooth. A smoothed strip (sigma 2-8 m, line or quadratic fit), a smoothed line
  height and a smoothed profile alone did not (lag-1 -0.3 to -0.5, or flattened crests). km 3-4: lag-1 -0.47/-0.29 to
  -0.09/-0.03, creases p99 1.4/2.4° to 0.6/0.7°, over 1° 48/69 to 1/6 per km, stacked 0.6/1.9 % to 0.1/0.1 %; km 7.8-8.8:
  -0.17/-0.26 to 0.06/0.01, p99 2.0/1.5° to 1.4°, steps unchanged (0.6-0.7 mm).
- Whole stage (km 0.06-13.55): collision 992 k faces, 235 cells, fullest 39 792 corners (44 085 before the level);
  creases p99 1.55/1.14°, over 1° 20/13 per km (48/43), steps p99 0.4/0.3 mm, stacked 0.7/0.3 % (about 1 %). Lag-1
  -0.39/-0.34 on the whole, -0.0 to -0.2 in every km (km 11 included since `keep_under_band`, below). Autopilot (`--car 2 --top-speed 25`) finishes in 904.0 s with the level (867.7 s before, its top
  speed not recorded); widest 4.7 m off at the 2.64 km hairpin (3-4 m before), full lock there and at 8.82 km
  (driveline radius 6-7 m).
- Driveline corners (2026-11-26): the traced route turns junctions and hairpin apexes as corners of 1-2 m radius (probe's
  "driveline turns" 38° at 2637.0 m, 67° at 2639.3, 51° at 8808.2, 38° at 12700.1: over the ortho, a Y-junction mouth,
  a hairpin apex and a 90° crossing; not the fit, which keeps the line on the road). `route::limit_curvature` (after
  the fit's smoothing; `profile::TIGHTEST` 5 m, `KEEP` 2 m) relaxes points on tighter bends but moves none more than
  KEEP from the fitted line. Uncapped, it cut 4-7 m through the trees at the 2.64 km junction (the road band follows
  the line), autopilot 899.6 s, widest off 1.3 m, no turn over 38°. Capped (probe turns, autopilot finish, widest off
  at 2.64/8.82/12.7 km): baseline 38/67/51/38°, 903.7 s, 4.5/2.6/0.9 m; KEEP 1.5: 67° at 2637, 48° at
  8803, 902.2 s, 3.7/1.4/1.1; KEEP 2: 75° at 2637, 48° at 8803, 901.4 s, 3.3/1.2/1.2; KEEP 3: 59°, 41°, 901.5 s,
  2.9/1.1/1.1. Creases p99 0.85-0.90° throughout. The 2.64 km kink stays (the junction's mouth is a corner within
  the cap); 8.82 km is rounded to 48°. Off-road cut is the price of a smoother line there.
- km 11 bumps (11.57-11.63, 11.72-11.78, 11.87-11.92 km): not drains but a narrow shelf on a steep side hill (DTM across
  the line at 11.57: flat to +1.5 m on the right, then -15 cm per 0.5 m; a bank rising +3, +8, +15 cm per 0.5 m on the
  left). The band's sampling stops at the first 0.2 m/m step across, so it is 2-4 columns (+-1 m) wide there, and
  the 1 m ground faces it only touches keep their unsettled corners on the terrain: a face with one corner settled on
  the band and two on the bank rises over the band's side, 1-2 cm above it at 0.75 m from the line (top surface
  alternating face, band, face every 2.5 m; creases 7-12° between lattice faces, 0.5 m/m terrain slope). `keep_under_band`
  (`build.rs`, after the settling) lowers a kept face's unsettled corners (all three where under half its weight is
  free) until none of the 91 test points (a 12-division barycentric grid) is above the band. km 11.3-12.0 (-0.75/+0.75 m): creases p99 7.7/5.8° to
  1.1/1.2°, over 1° 194/120 to 27/24 per km, lag-1 -0.34/-0.44 to -0.26/-0.17, steps p99 4.1/1.4 to 0.3/0.3 mm; none
  over 4°. Stacked rises (8.9/5.4 to 9.3/5.7 %): the kept faces lie just under the band along the narrow shelf, the
  top surface is the band. Controls unchanged: km 3-4 p99 0.58/0.71 to 0.57/0.64°, km 7.8-8.8 1.40/1.40°; cells the same
  (47 538 corners fullest in km 11.3-12.0). A corner comes down by the most any face on it needs, in every face on it:
  lowered per face, neighbours kept their corner and the ground cracked open in thin lines along the road's edge.
  Whole stage with it: creases p99 0.88/0.86°, over 1° 9/8 per km, lag-1 -0.10/-0.09, steps p99 0.2/0.2 mm, stacked
  0.8/0.4 %.
- Ortho (`--ortho on|off`, default on; `ortho`): the export is fetched per ground tile, near 128 m tiles at 0.5 m/px and
  vista 512 m at 4 m/px, each with an 8 px margin (272 and 144 px, so straddling faces and filtering stay inside the
  picture), cached as PNG in `<cache>/ortho/<m/px>/<E0>_<N0>_<side>.png`, one material and DXT1 texture per tile,
  planar UVs (row 0 north; the driveline lies on the road in the image, north up, not mirrored). Tiles on world multiples
  of their side. The service caps at 4096 px, answers PNG24, about 1.4 s per image, fetched in series. km 7.8-8.8: 172
  images (28 near, 144 vista; 4.1 + 7.4 MB), 176 textures, 1.7 s cached; drawn and collision faces as without it.
- Near ground detail (`--ground-detail DIR` with CC0 Poly Haven `grass_ground`, `rock_ground_02`; `--near-res M`; `detail`): the near
  tiles' material is a ReRbr layer material on UV set 1 (`ReRbrLayerUv`, ortho as `ReRbrLayerDiffuse`, grass then rock as grey luminance
  gains of mean 0.5 x magic 2, strength 1.4). Per face: flat tiles the grass (2.5 m) on world (x, y); past 30-50 deg slope the rock (1.5 m)
  takes over per vertex weight and tiles on the vertical plane facing the face (along the contour, height), so a bank is not the photo
  stretched down it (and the renderer's bank/ground detail, skipped for layer materials, no longer paints its crinkle). Same
  triangles (full stage 1 617 582), Textures.zip 30.4 to 31.8 MB. Shots at 1500/9460: bank grainy rock, flat ground mottled; the colour
  stays the photo's (the pale chalk banks are pale in the ortho). `--near-res 0.25` (native): km 7.8-8.8 Textures.zip 14.6 to 18.4 MB
  (whole stage about +50 MB), only a little crisper in shots, not default.
- White blotches in the fields are white bale wrap in the ortho (round, 1-2 m, with a dark shadow; found in tiles such as
  749564_621436), stretched over slopes; they stay with grass, wet and lighting off, so they are in the diffuse. `ortho::despeckle`
  (bright, nearly colourless components up to 12 m2 take their surroundings' mean; roofs stay) removes them in every build. Dark
  smears that remain are tree and hedge shadows baked in the photo.
- Horizon (`--vista`, default 10 km): the renderer's far plane is 10 km (`coords::FAR`), so the ring stops there, not at
  15 km. Far ring: 2.85-10 km, 80 m cells (92.9 k triangles at km 7.8-8.8, finest of 64/80/96/128/160/256 within 100 k),
  tiles of 2048 m coloured at 16 m/px (144 px, 96 images, 4.9 MB PNG cache, +1.4 MB Textures.zip), `LODOut` 12 000
  (range counts from the tile's centre; the far plane clips), no shadow caster. Seam: the ring starts 150 m inside the
  vista and lies 12 m under the terrain there, rising over 200 m, so the coarse cells stay under the vista's edge (no
  crack seen). Curvature d^2/2R from the nearest line point on vista and ring (0.7 m at 3 km, 7.9 m at 10 km). Terrain
  z13 over the 10 km box (7x7 tiles, 4.4 MB); the z13-18 archive is per zoom-6 tile, so tiles west of 5.625 E come from
  `6-32-21.pmtiles` (fetch picks the archive by tile; this stage's box just fits 6-33-21). Blank ortho (pure white or
  black over 2 % of an image) takes the image's average; SPW answers within Wallonia, which covers the 10 km ring here
  (outside it unchecked). Numbers km 7.8-8.8: drawn 302 k (vista 108 k, far 93 k; 209 k before), 268 ground images, first
  build 64 s (DEM and 96 far images), warm 2.1 s. No haze: `mist=0`; the renderer's air is the sky's, the ring's end
  shows as the hills' own colour against the sky. Shots at 400/2400/3600: far hills fill the valley gap and add ridges at
  the skyline, no seam or hole seen from the road (a view from above unchecked).
- Shots: road on the real cutting with clean edges; the valley in the distance; the ground one flat green and
  the near ground's grass ends at the vista.
- Shots with ortho (km 7.8-8.8, at 400/2400/3600): forest, fields and the photo's roads where the model has them, no
  tile seams seen; the forest is a picture on bare-earth hills (no trees), the renderer's grass still grows on it.
- Trees (`lidar`, `trees`; `rbr-track-maker trees --route R --from KM --to KM --lidar DIR --out F.json`): CHM on 0.5 m
  (class-4 maximum minus the tile's own class-2 ground, 2 m cells, holes filled), tops by Popescu-Wynne variable window,
  crowns by steepest ascent, kind by the share of ground returns in the crown (>= 0.25: broadleaf; provisional, chosen
  on a synthetic cloud, not yet on real tiles); no tree where over 0.3 of the crown disc's returns are class 1 or 9. Synthetic cones recovered within 0.5 m and 1 m; no real tile run yet.

- Real trees (`gltf`, `treeset`; `build --trees F.json --tree-models DIR`, both required together): the placements as
  crossed cards (8 triangles a tree) baked from CC0 Poly Haven models (`fir_tree_01` a/b/c nodes for conifers,
  `tree_small_02` for broadleaves; credit in the stage's comment and `tm-build.json`) through the writer's shared
  `trees::write` with cards-only prototypes (`prototype_cards`: no mesh, cards from 0 m; the models are 0.5-4.2 M
  triangles). Cut-outs come from `textures/<material>_alpha_1k.png` (the glTF's JPEGs have no alpha). Bake of all four:
  5.5 s, cached as `<cache>/trees/<folder>__<node>.png` + json keyed by file sizes, times and bake constants. Per tree:
  model, turn and +-5 % width hashed from its position; height the LiDAR's, width the crown's within 0.7-1.4 of the
  model's; it stands on the stage's `ground` (bridges and fit included). Checked only on synthetic placements (208 along
  km 7.8-8.8: all drawn, 1664 triangles); no real LiDAR tile yet. Photographs unlit (brightness 1): look unverified in the game.
- Road texture (`road`, `--road-texture DIR`; without it the flat grey, output byte-identical): CC0 Poly Haven `asphalt_02` 1k diffuse (grey, cracked; kept
  local in `rerbr-tracks/assets/polyhaven/asphalt_02` with SOURCE.json). The ribbon's u runs once over its width, v every median road width (3-7 m) so the photo keeps
  its proportions. The texture's mean is set per channel to the ortho's road colour x 0.65 (damp November; ortho is summer and sunlit): grey-only pixels
  (chroma < 0.07, not green) in a 2 m square on the line every 10 m, median per 100 m, then of those. Edges (outer 15 %) darken and warm, alpha fades them to
  nothing over the outer 5 % with a ragged edge that wanders along the road (Transparent material, whole-turn sines so it tiles). km 7.8-8.8: much of
  the road lies under canopy, only bare patches count: [0.277 0.325 0.344] -> [0.18 0.21 0.22], a little blue. Shots at 400/2400: believable worn dark asphalt
  with cracks, edges breaking into the verge; the photo's long crack runs along v, so it tiled into one endless line in a wheel track: texels
  under 0.75 of the mean brightness keep a quarter of the difference (`soften_cracks`), the crack now a faint wear line.
  Whole stage: the open road measures [0.565 0.577 0.591] -> [0.37 0.38 0.38], lighter than the forest km. No normal map, no per-section tint.
- Road texture source (2026-11-27, user: Chevron's asphalt "isn't right"; `asphalt_02` read as light, busy, crumbling against the video's uniform fine mid-dark tarmac): now Poly Haven `clean_asphalt` 2k diffuse (CC0, local `rerbr-tracks/assets/polyhaven/clean_asphalt` with SOURCE.json; fine-grained, grey, no cracks). Also fetched, not chosen: `asphalt_floor` (brown, big stones), `asphalt_track` (near black, coarse), `asphalt_pit_lane` (brown, stony). The mean is still set to the ortho's colour x DAMP x ROAD_GAIN, so the level did not move (road luma boxes 2.8-3.4 / 7.4-8.0 / 11.0-11.6: 91.5/82.3/63.3 with `asphalt_02`, 90.9/81.3/63.7 with `clean_asphalt`; video 75.6/91.7/57.9). Look: mottle 0.22 -> 0.14, tar patches x0.80/0.9 -> x0.88/0.94, joints x0.82 -> x0.9 (`road::texture_long`); wheel tracks (0.24 darker) were already there. Close crops against the video: cracks and blotches gone, surface even. Use `--road-texture ~/rerbr-tracks/assets/polyhaven/clean_asphalt` for the full stage; `scripts/track-maker/segment.sh` defaults to it. Not done: 1024-wide texture for finer grain (the 2k photo is box-filtered to 512 across the road), a roughness/normal map (the road path reads the diffuse only), wet sheen.
- Road look gains compressed (2026-11-27): the sections' `gain` (0.12-0.84, median 0.23, 7x) was fitted to the video's own exposure (canopy against sky), not to surface differences; our renderer is calibrated to Crequy instead. Local `bake/road-look.json` regenerated as `gain' = median x clamp((gain/median)^0.35, 0.8, 1.25)` (0.184-0.288; the original kept as `bake/road-look.exposure-fit.json`; tint, litter, markings unchanged). Pieces 2.8-3.4, 7.4-8.0, 11.0-11.6 (`segments/*-asph-gain`): road level steadier along the lane (about +-10 % luma, luma goes as gain^0.5), no look in the code changed.
- Road look (`look`, `--road-look FILE.json` with `--road-texture`; without it nothing changes): video measurement (55 frames, 250 m apart, box rows 590-640 x cols 520-760,
  median luma): video road 0.286 (RGB 0.31/0.28/0.24, warm), the old render about 1.5x lighter (0.43 at the same boxes, neutral). The JSON, by route metres, holds `tint` (x on the texture
  colour, [1.08 1.0 0.88] warms it to the video), `sections` (`gain` = `ReRbrLight` a,d of that stretch's road materials, `litter` 0..1) and `markings` (`edge`, `centre`). Gains came from
  two passes of video/render luma per 250 m (3-tap median, exponent 2.2: luma goes as gain^0.5): after pass 2 render 0.320 vs video 0.286 (ratio median 1.06, p10-p90 0.92-1.45; the high tail
  is boxes with verge or shadow); gains 0.12-0.84. The long texture (`road::texture_long`, 512 x 4096 = 8 periods, ~40 m before it repeats; two leaf levels, 0.1 open and 0.9 forest, so
  two textures; ribbon split by 4 %-gain steps into one material each, ~18) is `asphalt_02` blended from shifted copies per period (no seam), plus wandering darker wheel tracks, 6 tar patches,
  7 joints, mottling, leaves along the edges. Source is Poly Haven only (the original stages' tarmac textures, `ho_road01_a` etc. in `Maps/*_textures.rbz`, were looked at: gravelly with a green
  middle strip, not used). Paint (`road::paint`, `look::paint`): 13 cm edge lines 0.35 m inside the paved edge on roads at least 3.6 m wide, 12 cm dashed centre line (2 m dash, 4 m gap), 4 cm
  over the collision, drawn only. Markings (2026-11-27, read again from the 50 m frames of the whole stage and 25 m frames over 9600-11400; `side` left|right|both (default both) as seen driving, `style` dashed|solid, `width` m; old files unchanged): paint exists only from 9.7 to 11.3 km (plus a right edge line at about 230-330 and short junction lines at 2700 and 8750, not drawn except the first). Right edge line (the video's solid white line, always on the right, the bend's inside or the cut side) 9715-10490 and 10590-11310; no edge line 10490-10590; left edge line only faint and thin (8 cm), 10750-11170; dashed centre 9685-9725, 9820-9895, 10335-10400, 10490-10590, 10715-11060, 11170-11225, 11295-11330, solid centre 11225-11295 (tight bend); nowhere else. Local `bake/road-look.json` carries it (old list: `road-look.markings-old.json`). Line widths and the 0.35 m inset were checked in 8 sheets (9.6-11.4 km): no clear difference, constants kept. Alignment +-30 m. Not done: junction-mouth gravel/mud, a normal map, wetness; the paint blends over what lies under it if the
  renderer draws it before the ribbon (looked right in shots). The extra materials must be pushed to `names`, else `materials.ini` omits them and the meshes vanish.
- Paved width (`paved`, `--paved-width lidar|off`, the default with `--lidar`, off for the bench width; off is byte-identical in content): the bench `profile` measures is
  4.7/7.5/9.0 m (p10/median/p90) with verges; asphalt is darker than grass in the LiDAR's class-2 intensity (about 800-950 against 1100-1250, a few
  hundred moving between flights; `lidar::Point::intensity`). Per station (2 m): returns within 3 m along and 8 m across, median per 0.75 m window every
  0.25 m, asphalt level the 25th percentile within 2.5 m of the line, verge the 85th of all, threshold half way, contrast at least 180; the strip is the
  run of darker bins (gaps up to 2) holding or nearest the line, 1.5-9 m. Found at 81 % of stations (the rest: canopy, no contrast); paved width
  3.5/5.25/7.25 m raw, smoothed along the road (median 11 stations, sigma 4 m) 3.8/5.4/7.2 m. Over the ortho (`bake/paved/sheet*.png`, edges red/blue, line
  yellow) the edges follow the grey strip's edges on open road (1.2, 2.0, 4.5, 6.0 km), over-reach at junction mouths and yards (1.8, 5.4 km) and are
  unreliable under canopy (8.0, 9.6 km). The strip's middle lies -2.0/-0.25/+1.3 m (p10/median/p90, raw) from the fitted line, over 1 m off at 30 % of
  stations: the bench's middle is not the asphalt's. So the drawn ribbon and the road-material faces of the collision centre on the strip (`build::Paved`:
  width and middle offset per line point; `ribbon` and `Roadside` take the offset), at least 2.8 m wide and reaching 1 m either side of the driveline
  (wheel tracks stay on the road surface). The fit, the band, `level`, the bridges and the driveline are unchanged. Whole stage with it: autopilot 901.6 s
  (901.4), widest 3.3 m off at 2.65 km as before, probe creases p99 0.88/0.85 deg, steps p99 0.2 mm, unchanged. Video compare
  (`bake/compare-pw` against `bake/compare`): the road narrows to the photographed strip, the white ortho stripe beside the road (4.5 km) is gone. The
  video's "3-3.5 m of worn grey" is the dark middle of a 4.5-5 m strip with pale edges, which the ortho also shows. Not done: the ortho as a second
  source (grey, not green) where the LiDAR finds no contrast; moving the driveline onto the strip's middle.
- Near tree models (`treemodel`, 2026-11-26): within the writer's model range (40 m for these) each tree is a ~4.2 k
  triangle instanced model, the cards beyond. Solid parts (bark, trunks, dead branches) merge and thin by vertex-grid
  clustering to <= 1800 triangles in one flat colour (0.7 of the bark textures' mean); cut-out foliage (twigs of 4
  triangles, 0.8 M for fir a; 30 k leaves for the broadleaf) becomes <= 600 voxels, each a pair of crossed quads (4
  triangles) sharing a 32 px tile of the voxel's foliage rendered from outside (`trees::render`, 2x supersampled) in a
  1024 px atlas. Made in 0.5-3.9 s a model, cached as `<cache>/trees/<folder>__<node>.near` keyed by `NEAR_VERSION`,
  the constants and the cards' key; the colour grade applies to the tile atlas and trunk colour too. km 7.8-8.8 (2640
  trees): at most 105 within 40 m of one driveline point (all directions; 20 in an 80 degree forward cone), so about
  0.44 M model triangles; the viewer's frame statistics 1.72 M (at 400) and 2.61 M (at 2400) triangles against 0.56 M
  cards only at 2400: the renderer culls placements by their visibility cell, not each by distance. Near mean colour
  within 10 % of the cards' and the same grade; trunks are flat, bark relief is lost.
- Undergrowth (`shrubs`, 2026-11-26; `trees` also writes kind `shrub` within `--shrub-reach` M, default 40, 0 for none): SPW's
  class 4 starts about 2 m above ground (verge samples at route 3.0-12 km: 0-0.5 % of class 4 under 2 m, ~2-5 % at 2-4 m),
  the 0.3-2.5 m returns are class 0 (unclassified): 0.1-0.6 per m² at 0.5-2.5 m beside the road, 25-65 % single returns (not
  a discriminator), class 0 also holds cars, fences and wire at the road. Shrub = a seed on a 1 m grid whose 2 m disc holds >= 3 returns
  (class 0 at 0.5-3 m; class 4 under 3 m only where none reaches 3.5 m within a metre), densest first, 2 m apart; dropped near
  class 1/9 returns (3 m) and where the returns in 3 m run along a line (axis ratio > 4: fences, walls). Height the highest return within 1.5 m.
  km 7.8-8.8: 2240 shrubs in 40 m (688 at >= 5 returns, too sparse beside the video's wall of scrub); whole stage 31 048. Drawn as cards only
  (CC0 Poly Haven `shrub_02` a-d, willow-like, 1-2 m; `shrub_03/04` are 0.2-0.4 m sprigs, rejected), 8 triangles each, width 0.8-2x the model's:
  km 7.8-8.8 +18 k drawn (319 k -> 337 k); whole stage +249 k (1.625 M -> 1.874 M); frame statistics per view +4 k (400, 2400) to +71 k (full stage,
  at 6000). Shots (400, 2400 km stage, 400/3000/6000 full): scrub on the cut banks and verge, willow-like, dark olive; the video's understory
  is denser (hedge wall under the crowns). Unverified: cars on the verge, hedge walls in villages (whole stage), the game's own lighting.
- Dense bushes and hedges (2026-11-26): `shrub_02`'s cards were one thin willow sapling (a few % of the card's texels), read as twiggy weeds.
  `treeset::bushy` rebuilds each view of the atlas as 7 overlapping copies of the other views (mirrored, 0.7-0.85 scale, shifted +-85 texels,
  back to front) and dilates the foliage 2 texels (colour x0.8): a leafy mass, same 8 triangles. Compared in shots on km 7.8-8.8: plain cards,
  bushy `shrub_02` (chosen: dense olive-brown mass like the video's scrub), `fir_sapling` a-c (CC0, downloaded, not used: dark conifer saplings,
  the verge there is deciduous; bushy copies of them became flat green boxes). Hedges: the elongation rule (axis ratio > 4 in a 3 m disc)
  dropped every narrow clipped hedge. Evidence (km 3.3-5.8 and the village at 4.0, LiDAR beside the SPW ortho): class 0/4 returns at 0.5-3 m
  on a hedge row number 60-160 in the 3 m disc (11-34 a metre, 1.5-1.9 m tall, 1 m wide, 40-60 % first-of-many returns), the strays on
  elongated seeds (flight-line dots, wire, fence runs) 0-15 (the histogram over 1500 seeds is bimodal: peak at 5-10, hedges 125-160, a thin
  valley between); classes do not tell them apart (hedges are class 0 or 4, walls of yards class 4 too), nor does the return number. Rule:
  an elongated seed with >= 30 returns in the disc is a hedge, placed on the mean of the returns within 1.5 m, 0.9 m apart from any shrub
  (the 1 m grid makes it about a metre), height the highest return, radius 0.9-1.5 from the width (3.46 sigma across). Wider hedges (> 2 m, most
  road hedges) were never dropped: their seeds pass the ratio. Shrubs also keep 3 m from the line (trees 5.5): road hedges stand at 3-4 m
  (`SHRUB_CLEARANCE`). Counts: km 7.8-8.8 2240 -> 2534 shrubs, km 2.8-4.0 (fields) 3417 -> 4069; seeds are limited by the returns, not the spacing
  (spacing 1.4 gave the same count, >= 2 returns +29 % with no visible change). Drawn triangles do not change by more than +0.2 k to +4 k a view
  (frame statistics 1.73 M at 400, 2.61 M at 2400, 4.36 M at 3400; 8.6-10.7 ms drawn only), the bushy cards are the same 8 triangles.
  Not done: near models for shrubs (the model path needs one 600-voxel model per bush at thousands of bushes: not cheap).
- Near shrubs (2026-11-26): beside the road (3 m clearance) a card is 2-3 m wide and fills the view at 2-5 m: the 256-texel views of
  a willow sapling made flat blocky leaves several cm long. Fix (`treeset::bushy`, `SHRUB_VIEW`): the shrub atlas is rendered from the
  glTF at 512 texels a view (2x supersampled, cached as `<key>#bush`) and each card is a dome of 26 small mirrored copies (0.4 of the
  card, five rows), dilated 3 texels: leaves read half the size against the bush and twice as sharp, still 8 triangles a shrub. Shots (video-compare
  750, 3500 m): fine olive-green foliage, no card planes visible, far look unchanged (8000, 8500). Whole stage 1 914 162 drawn triangles
  (unchanged), frame statistics within 0.3 % of before at 400-8500; atlas 2048x512 a model, 4 MB. Per-shrub size checked: height is the
  highest return, width 2 radius from the returns' width, clamped 0.8-2x the model's 1.56 m: no extra scale. Not done: a top card
  (the cards have no horizontal surface; hedges seen from above read as stacked planes), near models (the voxel path costs a model a bush).
- Hedge shape (2026-11-27, Chevron route 5.5-6.5 km against the video): the video's roadside hedges are 2-3 m dark walls with a ragged top
  of bare twigs; ours were bright olive, rounded and read as separate bushes. Heights: shrubs near the road (trees JSON, 10 m of the
  line) have median 1.4-1.6 m, p95 1.8 at route 6.0 km (video 2.3 m by the pixel scale at 9 m, f 537 px) but p75 2.7 / p95 3.0 at
  6.25 km (video 2.8): leaf-off returns miss the twigs of the top, so the highest return under-reads where the hedge is thin. Cards
  carry the height exactly (no scale loss). Fix: `treeset::SHRUB_HEIGHT_GAIN` 1.3 at placement (cap 3.2; the JSON is unchanged),
  `GRADE_SHRUB` x0.58 (near black-green), the atlas dome (`SHRUB_ROWS`) flattened into a box-like mass with foliage to 0.8 of the card
  and 45 dark twigs a card (`twigs`, 5-15 % of the height, forked, 0.1 m wide) standing out of the top; `SHRUB_VERSION` 5. Gaps:
  hedge shrubs are 0.9 m apart with 0.9-1.5 m radius, so overlap is not the cause; the flat-topped cards remove the lumpy skyline. Still
  8 triangles a shrub. Shots: `bake/shots-hedges/hedge-route{6000,6250}-{before,after}.jpg`. Not done: hedge strips along the axis,
  a height gain only on hedges (shrub kind carries no hedge flag), collision.
- Roadside sightlines (2026-11-27; `shrubs::tidy`, `treeset::shrub_gain`; audit of the 54 compare-11 sheets, route 250-13500 m, 108 spot-sides within 15 m, by eye against the video):
  open grass / low hedge / tall hedge / woods edge / bush clump matched 81 of 108 (75 %) before. Misses: 27, of which about 15 trace to the alignment (the LiDAR
  and the render agree: e.g. route 4500 right, class 4 returns 1.6-3 m at 3-6 m, and the video shows that scrub 50 m later, frames 4550-4650) and 6 to
  code: understorey fill (all shrubs of the woods at 8.75-11.0 km are `fill`, the LiDAR has none under the crowns) seeded on the cut banks, where the video
  shows bare leaf litter (9.5, 9.75-11.0 km right); lone low shrubs on open grass (13.25 right, 4.5/4.75 left); a flat 1.3 height gain made 0.8-1.1 m scrub
  (LiDAR p50 0.8 at 4.25 km left, video about 1 m) 1.5-1.7 m walls. OSM hedge fill (259 shrubs) and the trees kinds were not the cause at any audited spot.
  Fix: `shrubs::tidy` after the understorey step drops fill shrubs within 10 m of the line on ground steeper than 0.6 (rise over 3 m): 2161 of the stage's
  fill shrubs; and non-fill shrubs under 1.0 m with no shrub within 3 m: 127. `shrub_gain`: gain 1.0 under 0.9 m measured rising to 1.3 at 1.5 m (fill keeps
  1.3). After: 87 of 108 (81 %); changed sheets are 9.0-11.75 km and 8.75, 13.25. Not fixed: tall hedge walls 1.5-2 m where the video shows 1 m scrub on
  banks (4.25 left: LiDAR 0.9-2.4 m tops), hedges in villages that the LiDAR has and the video shows cut. Drawn triangles 2 743 811, fullest cell 55 389.
  Shots `bake/shots-sight/` (video, before, after). Shrubs do not collide.
- Hedgerows and field trees (2026-11-27; `treeset::hedge_shape`, `shag`, `crown_fill`, `FIELD_CROWN_GAIN`; audit of the compare-15 sheets, 24 spots read from contact-02/04 plus LiDAR queries at 5000, 5250, 6000, 6500, 6700, 12000, 12400): video against render. Hedges: the render lined stretches (5.0-5.5, 6.0-7.0, 12.0-12.75 km) with one box atlas (four copies of one look), one grade, flat-topped; the data is not that uniform (height sd 0.3-0.6 m per 100 m of road hedge, 1.3-1.7 m mean) but 0.9 m spacing and overlapping cards make the skyline the maximum envelope. Field trees: (1) `tree_small_02`, one of two broadleaf models, is a slim sapling: its foliage fills 0.5 of its card, and the card width was set as if it filled all of it, so every tree drawn from it was half the LiDAR's crown (the lollipops); jacaranda fills about 0.9; (2) the LiDAR crown is the watershed region's disc, a stand's regions tile the canopy, a solitary tree's is its whole spread (the 6.5 km oak is height 20 m, radius 7 in the JSON, drawn 4-5 m across). LiDAR misses were not the cause where checked: the 6.5 km oak and the tree lines are in the trees file (28 trees within 40 m); a sparse-crown pass for leaf-off trees (raw class-4 cells >= 4 m with no smoothed support, 2+ within 3 m) added 2 trees in 39 912 (tried, dropped): the bare trees the video shows beside 5.25 km have no returns in the cloud (class 4 above 5 m: 2 in a 36 m square, class 0 none). Fix, all at placement (the trees JSON is unchanged, no new bake): `crown_fill` measures each model's foliage share of its card from the atlas (columns with 3+ covered texels, mean of the views) and the width multiple is over the foliage; broadleaf width range 0.5-2.2 (was 0.5-1.5); a broadleaf outside the woods (not `fill`) gets crown x`FIELD_CROWN_GAIN` 1.25; broadleaves over `BIG_TREE` 9 m take a model within 0.8 of the widest fill (jacaranda) except one in 5. Hedges: non-fill shrubs get `hedge_shape` (smooth hash noise: height x0.75-1.25 over 9 m stretches, x0.7 on a fifth of 4 m stretches, +-10 % each; where a 6 m noise is under 0.17 the hedge opens, 9 % of shrubs dropped; a hedge within `NEAT_REACH` 25 m of a building footprint is trimmed: height within 5 % of its own, at most 2 m, box atlas) and a look chosen by its 12 m cell (one in three its own): 7 new atlases of the same four willow models, `#shag` (olive, uneven lifts +-0.16, copies 0.3 size spread, 12 % of the upper copies missing), `#shagyellow`, `#shagbrown` (leaf texels re-coloured at constant luma, stems keep the grade's), `#shagbare` (35/55 % of the copies missing, 140 twigs): weights olive 4, brown 2, yellow 2, bare 2; the box atlas stays for villages and the understorey fill. Atlas +7 x 4 MB; `SHRUB_VERSION` 7. Triangles: whole stage 2 739 235 drawn (2 743 811 before), 86 955 of 87 713 trees as cards (695 640 triangles, 133 362 stored model triangles), fullest cell 55 389 (unchanged); shrubs and trees still have no collision. Calibration (same pieces km 4.8-7.2 and 11.8-12.9 built before and after from one tree, `vmeasure.py` over 11 frames, render/video luma median, dRG/dBG): crowns 0.89 -> 0.91 (+0.044/-0.059 -> +0.059/-0.045), shrubs 0.79 -> 0.80 (+0.030/-0.033 -> +0.040/-0.027), verge 1.03 -> 1.08; the whole-route 1.1-1.25 / 1.18 figures above come from 42 frames and these 11 are heavier-hedge, so only the change is comparable: within 0.05. Shots `bake/shots-hedgerows/hedgerows-NNNNN-video-before-after.jpg` (5000, 5250, 5500, 6000, 6500, 6750, 7000, 12000, 12250, 12500, 12750; video, before, after; piece builds, the after panel's caption shows the piece's own metres). Seen: the 6.5 km oak and tree lines are broader with real crown mass, 1260 (6.0 km) hedges are shaggy and mixed-tone against flat boxes; 5000 hedges change little (they are a trimmed look already). Not done: the woods' mid-distance strips (50-400 m; they are the fill trees, crown radius 0.2 x height, 2-4 m, and the renderer's blue in-scatter, not tested), a higher card resolution for crowns (VIEW 256 is shared), hedgerow trees where the LiDAR has none, near-hedge collision. Unverified: frame time.
- Road and verge on the asphalt (2026-11-27). (a) Verge grass: a tuft's crossed cards are 0.7-2.6 m wide and turn freely, and tufts stood from 0.6 m off the paved edge, so the near ones lay over the road; a tuft now moves out until half its width plus 0.15 m clears the edge (`grass::Context::clear`, `build::clearance`, the nearest road anywhere), dropped where it still does not; a strip's ends and middle keep 0.15 m off. The renderer's GPU grass makes nothing on a track-maker stage (`grass: 0 ground triangles`). (b) Paved strip bulges: over the stage 1 776 m of road were drawn 1 m or more wider than the 200 m running median of the widths (526 m by 2 m), runs of 20-70 m the 22 m median keeps (km 3.0: 7.5 m on a 4.2 m lane, the strip into the trees); where a station's width exceeds that median by over 1 m the edge farther from its own running median takes that median (`paved::trim_bulges`): 586 m and 100 m left (simulated on the stage's `--paved-dump`). The route line runs along the lane's right edge at km 3.0 (orthophoto), so the strip is right to sit wholly left of it. (c) A ground stripe along the road (km 3.0, a brown line 2.4 m left of the line, in every flag set): the ribbon's 5 columns lay 1.4 m apart on the collision band's 1 m columns, whose crown rose over the ribbon's chord by more than its 2 cm lift; each pair of ribbon columns now lifts by the most the surface rises over their chord at 5 probes (at most 0.1 m). Gone in TM_seg 2.8-3.3.
- Foliage colour against the video (2026-11-27; 26 sheets every 500 m, pixels with saturation over 0.15 and hue 15-170 degrees above the horizon band; piece km 7.4-8.0, 11 sheets). Before: crowns hue median 51 against the video's 58 degrees, orange-brown (hue under 45) 34 % against 17 %, saturation 0.55 against 0.36. The tints' blue gain was 0.016 (leaf B/G 0.05); now 0.6 of the green gain, red 8 % lower, the brown tint's weight 2 -> 1, conifer blue 0.03 -> 0.075, shrub 0.04 -> 0.055, bracken (0.085, 0.07, 0.04) on 1 of 4 low understorey shrubs (was 3). Piece after: hue median 68 against 65, orange 15 % against 14 %, verge band orange 22 % against 20 %; saturation hardly moves (0.58 and 0.53 against 0.35 and 0.33): the whole frame is about twice the video's (non-sky median 0.47 against 0.24, road included), the textures' and the tone curve's vibrance, not the tints. The foliage is also darker (value 0.17 against 0.21).
- Collision cell size (2026-11-27, `rbr_btb::col::cell`): a cell's vertex count is 3 per face until 21 845 faces (65 535 corners), and past that a converted stage's cell holds each distinct corner once (about a third as many on ground meshes); the build fails only over 65 536 distinct corners, roughly 130 k faces. A "fullest cell 65 457 of 65 536" is 21 819 faces, not a near miss (TM_chevron 2026-11-27, driveline s 2 520). The 65 k readings above were never a limit.
- Hedge evidence (2026-11-27; `shrubs::clear_verge`, `VERGE_GAP`, the cap in `treeset::place`; video inventory, 212 spots with a wrong/extra hedge, 20 ok): sources within 6 m of those objects (spot counts overlap): LiDAR open shrubs and hedges 156, LiDAR wood fill 92, build-time understorey 79, OSM fill 2 of 238 (whole stage 47 919 shrubs: 18 349 open, 21 711 wood, 7 600 understorey, 259 OSM). No LiDAR-side discriminator: shrubs of 2 m or more stand within 8 m of 70 % of the extra spots and of 76 % of the ok ones, ground slope is no higher (median 0.13 against 0.17), height is not overstated overall (drawn p75 / video's estimate 0.80 at ok spots, 0.85 wrong, 1.04 extra), poles are 111 in all; extra spots are only a little sparser (3.5 against 4.8 neighbours within 3.5 m). What the sheets do show: a card is as wide as the crown (2 x radius, up to 3.6 m) and the shrubs stand 3.4-4 m off the line, so cards lay over the asphalt (camera inside a hedge at 10.6, 11.2, 12.7-12.95 km). Fix: after the barrier step every shrub's radius is cut so its card stays 1 m off the paved edge (half the fitted width), dropped under 0.5 m: 1 998 narrowed, 4 279 dropped; and the hedge swing (x0.75-1.375) cannot take a hedge over 1.3 x its highest return (it reached 4.4 m against the video's 2-3). Whole stage: drawn 2 747 615 -> 2 702 919, collision 1 308 047 and fullest cell 55 389 unchanged. Spots (video-compare, TM_hedges before/after, crude luma metric over the side bands against the video: improved when the band's distance to the video falls over 4): 33 improved, 157 unchanged, 22 worse of 212; ok-hedge spots 1 / 19 / 0; by eye the camera-inside spots are fixed (11200, 12725, 12850-12950), the worse ones lose verge scrub the video has (7700 left, 2050 left). Not fixed: the video's open grass or low scrub where the LiDAR shows 2 m vegetation (alignment drifts up to 37 m, flight and video differ in date), wood fill walls beyond 4 m. Shots `bake/shots-hedge-evidence/`.
- Verge grass (`--verge-grass on|off`, default on from the strips below; `grass.rs`, 2026-11-27): the video's 0.5-3 m strip beside the asphalt carries tufts of long
  grass, dead straw stalks and weed clumps (km 1.25, 4.75, 6.0, 12.35); ours was painted ground only. Tufts 0.6-3 m outside the paved edge
  (`verge::stations`, both sides), a candidate every 0.5 m, kept 45 % in the open, 90 % within 2-3 m of a shrub, hand fence or OSM barrier
  (rough, x1.35 taller), 10 % within 8-16 m of a building footprint (mown, x0.5); none on yard/drive surfaces, footprints, side-road stubs
  (half width + 2 m) or within 1 m of OSM walls and fences. Mix 58 % green-olive, 30 % straw/brown, 12 % weed leaves; 0.35-0.9 m tall (x gain). Texture:
  procedural blades drawn in `grass::atlas` (no game or Poly Haven picture; Poly Haven's `shrub_03/04`, `grass_ground` were not used), gain x0.5
  for the dull wet light. Drawn by the tree writer as a crossed pair (`rbr_btb_writer::trees::card_count`: an atlas of two square views is a pair,
  4 triangles; trees keep four), no collision, `LODOut` 80 m. Cost: 0.8 tufts a metre of road side, 7.7 k triangles on km 5.4-6.6 (1.8 % of the piece's
  435 k); the budget +5 % of 2.29 M allows about 1 tuft a metre a side. Shots `bake/shots-verge-grass/`: tufts stand on the verge and read as
  rough grass at 1-4 m; they are sparse against the video's continuous strip (the budget), and the pale lit ground between them is the photo's.
  Unverified: the game's own lighting, shadow cost of cards (the tree writer casts shadows).
- Verge strips (default on since 2026-11-27; `--verge-grass off` drops tufts and strips; `grass::strips`): the tufts were too sparse, so a
  band of strips stands between them: per side three rows of long vertical cards (one card, 2 triangles; `card_count`: a single square atlas
  is one card) 0.8-1.2, 1.4-1.9 and 2.1-2.6 m outside the paved edge, each end at its own offset (+-0.3 m, so the strip is oblique), 1.8-4 m
  long, 0.28-0.42, 0.32-0.5 and 0.36-0.58 m high (x1.7 beside rough ground, x0.5 and 12 % kept among buildings), neighbours overlap by up to 1 m
  and one strip in ten is followed by a 3-8 m break; same skips as the tufts (`blocked`, gutters: none if any station of the strip has `paint`
  false). Atlas: 512 px square, 1 600 candidate blades stretched about 6x across the card; blade length = random 0.3-1.0 x clump bumps x a ramp
  over the outer 35 % (so the top is ragged and the ends fade in), 8 % dead stalks above the rest; green (92 % green) or straw (50 %) model at
  0.31 of the palettes (the first shots were boards, flat-topped, olive-yellow). Tufts cut to keep 0.2 open, 0.6 rough, 0.05 mown. LOD 100 m
  (tufts 80 m). No collision. Whole stage: 23 443 strips (46 886 triangles) + 12 504 tufts (50 016) = 97 k, drawn 2 399 776 against 2 295 802
  without grass. Shots `bake/shots-verge-strips/` (`v3_dNNNNN`, driveline s = route m - 10; `after_*` the first, boardlike version). Beside
  fences and in the hedged lane (5990, 12340) it reads as a dark green rough band; in open pasture (1240) it is still scattered dark clumps with
  pointed ends, not the video's even strip. Unverified: the game's lighting, shadow cost, aliasing at 50-100 m.
- Overhead lines (`poles`, `lines`; `rbr-track-maker poles --route R --from KM --to KM --lidar DIR --out F.json`, `build --poles F.json`;
  2026-11-26): class 15 holds only the high-voltage line (Chevron: one double-circuit pylon beside the road at route 0.9 km, 3 280
  returns, 11 wires, 58 m, legs 7 m half width, cross-arms 19.7 and 11.6 m, wires 33 m over the ground mid-span); the low-voltage poles
  and their wires are NOT in the cloud (wires never; poles are 2-10 class 0 returns up a 0.3 m column, a few class 1). Pole = >= 2 class 0/1
  returns within 0.75 m spanning 1.5 m with the top >= 5.5 m, no more than 3 other non-ground returns above 2.5 m within 3 m (a tree
  has hundreds) and <= 2 class 1 within 5 m (roofs); drawn height top + 0.3 m, at least 7.5 m. Whole stage 111 poles in 57 spans (mostly the
  stretches at 4.4-5.2 km every 37 m 4-5 m off the road, matching the ortho's pole shadows; none inside forest or the first 0.4 km
  where the video's lines run behind walls and trees, so recall is below the video's), 1 pylon. `poles::link`: greedy shortest first,
  spans <= 90 m, two neighbours, no ring, no turn sharper than 100 deg. Pylon wires: class 15 returns clustered per 10 m along the
  line's axis (offset, then height) and chained (>= 4 clusters); drawn as thin triangular tubes.
  Drawn (`lines`, `build::overhead`): pole = 8-sided tapered cylinder (17 -> 11 cm) in a wood grey with a cross-arm, three wires a span
  (sag span^2/1800 m, at most 3, 3-sided tubes 7 cm, 4+ pieces), the pylon as four tapering legs, a frame and crossed braces per 8 m
  panel and cross-arms (steel material), HV wires 12 cm; all within 600 m of the stretch. A pole closer than 0.5 m to the paved strip is
  dropped. Poles within 15 m of the driveline and a pylon's lower legs near the road are collision (ground surface id); wires never.
  Whole stage: 4 658 triangles of 1.917 M drawn (352 collision), probe creases 0.88/0.85 deg unchanged. Thin wires dash in a still frame
  (no MSAA; the game's TAA should close them, unverified); 7 cm is the compromise.
  Hedge or fence or wall (shrubs): the cemetery wall at 0.25 km (right, 1.5-2 m, flat top) is class 0 like hedges, short-axis spread 0.3 m
  like hedges, mean height 2.0 (1.7-2.3) against 1.0-1.5 for road hedges but tall hedges overlap, intensity 790 against 700 (weak): no
  LiDAR-only rule separates it; OSM `barrier=wall|fence|hedge` would (not fetched). A wire fence (km 0.45, 10 seeds) is low and flat: 31
  returns averaging 0.6 m, spread 0.07; hedges average 1.0-3 m (97 % of 572 seeds in km 0.06-0.7): hedge seeds need a mean of 0.8 m
  (`HEDGE_MIN_MEAN`), dropping 15.
- Look against the video (2026-11-26; sheets `bake/compare-look/` against `bake/compare/`, same camera). Cause of the teal, frosty banks: the
  ortho itself. SPW's 2023 summer photo is blue-green where it is shaded (near tiles, pixels under luminance 70, 30 % of all: blue over red
  1.3-1.7 against 0.9 in the sun; canopy seen from above is the same dark green-teal), and the bank is that photo draped down; not the
  detail layer (a build without `--ground-detail` is as teal), not the renderer (`--no-relight`, `--reflections off`, `--weather damp`,
  `--wear worn` and heavy clouds leave it unchanged). Cause of the pale fields: also the ortho, a dry summer: straw and stubble pastures
  (a share of 18 % of near pixels is beige, R/G 0.93-1.1, G/B > 1.08), the 16 m/px far images are dark green (mean 65/78/71), not pale.
  `ortho::november` (after the road's colour is read, `Input::ground_grade`, so asphalt keeps its colour; every ring): straw goes to
  pasture green, cool pixels (B/R over 1, some colour, not sunlit) to leaf-litter brown, the darkest lifted 1.7x. Triangles unchanged.
  Banks read brown and tan, fields green; not done: a hue-faithful litter (banks are the draped photo, smooth), the pale road-edge strip
  (a light, low-chroma verge pixel of the 25 cm photo) and the grey-white far hills (the far photo's forest plus the renderer's air).
- Pale far hills (2026-11-27, km 1.5, `TM_chevron` 3.2 km piece): cause is the renderer's haze, not the far photo or its material. Far forest mean RGB: video 55/63/67, render 113/114/107; photo 65/78/71 (16 m/px). A test build with the far-ring photo x0.6 darker moved the render's hills only 123/130/127 -> 118/122/120 (about 11 % of the photo's change survives; the rest is fog colour 150/152/153). Fix is in the renderer's distance haze (out of scope for the build side); the build's far grade is unchanged.
- Cross-section against the LiDAR (2026-11-26; 637 stations every 20 m with a paved strip and class-2 cover, `bake/shots-verges/xsections.png`;
  a scratch dump, not committed): the built collision (terrain z17 through `profile::level`) follows the real road. Over the strip, mean |dz| to the
  LiDAR 2.3 cm median (p90 5.2; the point cloud's own noise is 2.3 cm rms in 0.25 m bins), the terrain alone 2.0. Crown (middle over the strip's
  edges) median 4.6 cm real, 4.4 built; crossfall |%| median 2.64 real, 2.32 built, signed regression built = 0.84 x real (the terrain alone 0.92),
  rms difference 1.9 points (terrain against LiDAR 1.5): `level`'s 8 m smoothing takes about 15 % off crossfall that changes within 16 m, no
  systematic loss (mean -0.13 points). Edge drop to the verge median 6.5 cm real, 4.2 built; within 2 m outside the strip |dz| 6.0 cm (terrain 4.3). Ditches
  (10 cm or more under the edge, rising 5 cm after): 19 % of edges in the LiDAR, 7 % built (the z17 terrain, 0.95 m pixels, blurs 10-20 cm ditches);
  the deep ones (30-70 cm, km 3, 7.6, 10.8) and banks are there. Nothing changed in the collision. Verges are `ground_surface` 113 = `Grass_Soft_Dry`
  (class grass, mu about 0.63 against tarmac 1.26 and gravel 0.79, `notes/ngp.md`): soft and slow, right for a wet Ardennes verge; gravel yards and
  tracks are grass too (no gravel id beyond the strip).
- Verge cut (`--verge-cut off` to skip, default on with `--lidar`; `ditch.rs`, 2026-11-27): the near ground takes the LiDAR's class 2 returns past the paved edge, 0-7 m: bins 1 m along x
  0.25 m across, each the median of its returns (>= 2) over `bare` (terrain through `profile::level`) less the stretch's datum offset (median over the strip, +-4 m); cut = bin
  difference by bilinear sampling over valid bins only, zero on the strip and for 0.7 m past its edge, up over 0.5 m, held to 5 m, faded to 7 m, zero where bins are empty (hedges, walls,
  drive mouths), faded in over 2 m from a side-road stub; added to both `ground` and `bare` (trees and hedges stand on the cut; no cut under a bridge deck). The 1 m collision cells
  within 11 m of the line split into four 0.5 m cells where the ground's edge middles or centre lie over 5 cm off the 1 m faces (`build::SPLIT`; an edge shared with an unsplit cell stays straight, no crack).
  Why 0.7 m: with the cut from 0.25 m, ground faces kept across the band's edge lay under the wheel tracks where the road is narrow (stacked 0.80/0.37 % to 0.92/0.55 %, steps 1/km): zero near the edge keeps the probe's.
  Whole stage 0.06-13.55 km: collision triangles 933 656 to 1 307 017 (+40 %), drawn 2 389 354 to 2 762 715, fullest cell 38 769 to 55 389 of 65 536 (the cut roughly doubles near-road triangles on ditch-heavy stretches, e.g. km 2.8-3.5 61 k to 91 k; a stage with more hairpins or ditches than Chevron needs a larger `SPLIT`); `SPLIT` 0.07 tried: drawn 2 666 457, collision 1 210 759 (-7 %), creases and finish the same (0.73/0.74 deg, 901.71 s), but the fullest cell 59 805 (the cells pack differently), so 0.05 stays, probe -0.75/+0.75: creases p99 0.74/0.74 deg (0.88/0.85), median 0.09 (0.11), steps over 2 mm 0/km, stacked 0.80/0.37 % (0.79/0.34); drive finish 901.71 s (901.58).
  Lumps (2026-11-27, `ditch::despike`): a 1 m bright-green mound at s 7005-7013 left (6.5-7.3 km piece) was the cut itself, not an edits patch (`patches` emptied: still there) and not the terrain (`--verge-cut off`: gone): class 2 returns 0.65-0.86 m over the terrain on a 3 x 3 m block in front of a hedge, edges 1 m wide (shrub taken for ground). A bin more than 0.25 m over the median of the bins 4 stations either side (same distance from the edge, >= 5 valid) takes that median; a bank along the road passes. Whole stage: 366 bins changed, clusters of 8+ at s 85-92, 131-146, 1387, 2217, 2458-2607, 3563, 5817-5843, 6864, 7013, 9785-9812, 12288-12302, 12732 (+0.4 to +1.2 m); fullest cell 31 995 to 31 941 at 6.5-7.3 km, no density added.
  Cross-section (556 edges every 20 m, bins 0.25 m, the built collision against class 2; scratch script, not committed): edge drop median real 4.2 cm, built 3.4 to 3.6; ditches (>= 10 cm under the edge,
  rising 5 cm after, within 3 m) real 30.9 %, built 9.9 to 14.7 %; |dz| within 2 m outside the strip median 5.0 to 3.8 cm (p90 13.2 to 9.2). Not reached: the first 0.7 m past the edge (the edge drop) and
  ditches under 0.5 m wide or closer to the edge than 0.7 m; the cut runs 1 m bins along, so ditch ends are rounded. Shots `bake/shots-ditches/` look the same (ditches are low in the video's view).
- Side roads far and unpaved tracks drawn (2026-11-27, `sideroads`, `tracks`): side roads are drawn out to 170 m along the way (`osmroads::DRAWN_LENGTH`, stopped where the drawn ground ends, 150 m from the line), on a grid of the collision ground plus the drawn-only ground; collision stays on the first 45 m (`SideRoad::solid`), so the collision cells are unchanged (largest 56 781 of 65 536 on km 2.0-3.4, same as before). With a road look they take the material of the stage ribbon's section beside them (the base material has no light gain and showed pale). Unpaved ways (`--yards osm` with `--ground-detail`; `tracks::style`): `track` grade 3-5 or dirt/ground, unpaved `service`, `path`/`bridleway`/`footway` with an unpaved `surface` are two wheel ruts with grass between (`ruts`), grade 1-2, gravel and compacted a stony strip (`gravel`); both photo-derived from Poly Haven `rock_ground_02` and `grass_ground` (CC0, the folder of `--ground-detail`, nothing new), DXT5 128x512 over 6 m, drawn only (the loose ids stay), widths from the tag else track 3.5 / drive 3 / path 1.8 m, from 0.8 m past the paved edge to 80 m from the line, flared 40 % over 5 m at the mouth, narrowing to half over the last 8 m. Ways `drivable` no longer include any way with an unpaved `surface` tag (they are tracks now, not tarmac stubs). Trees and shrubs within half the width + 1 m of a track are dropped. Chevron km 2.0-3.4: 5 side roads, 11 track runs (1126 m, 8 424 rut and 272 gravel triangles), drawn 560 167 to 569 416 (+9.2 k net of 3.8 k trees dropped); whole stage not built. Colours were tuned from above (`--height 25 --pitch -80`), not at driving height, where no track was in view at the sheets checked. Not done: track ends at gates.
- Side roads continued, branched, drives (2026-11-27, `osmroads::branches`, `sideroads`): a side road is followed to the drawn ground's edge (`DRAWN_REACH` 152 m from the line, at most `DRAWN_LENGTH` 260 m along the way) instead of 170 m along; it narrows at its far end only where the road truly ends (a way's end inside the ground); one that runs out of ground, or that another road goes on from (`open`), keeps its width, so nothing stops mid-field. Drivable ways crossing or ending on a side road's centre line past its mouth (1.5 m, not back along it, not into the stage road's own 14 m) are `branch` side roads, both ways from the node, three roads deep, drawn only (`solid` 0, 8 mm under the road they leave where the two overlap, first metre sunk, flared like a mouth); they are not in the verge's `quiet` list, fences and trees keep clear of them as of any side road, and their ways are not drawn as tracks. Paved driveways: `service=driveway` with a paved `surface` tag (an untagged one stays gravel as `yards` paints it) is a drawn-only stub, 40 m, 3 m wide (one on Chevron, not at a sheet checked). Chevron (pieces 0.06-3.5, 3.5-7, 7-10.5, 10.5-13.55): 28 side roads of which 10 branches, 3 130 m (about +820 m, +6.6 k triangles over the 170 m cut, 8 per metre); collision cells untouched (largest 57 042 on 0-7 km). Sheets from above at 68, 2205, 12705, 13226: the village streets at 12.65 km and the farm lane at 2.2 km go on to the ground's edge; 1727/1777 end at a T whose continuation is an unpaved track (drawn as ruts). Seen, not fixed: at an oblique mouth (68 m) the side road's start is cut square, a pale tab sticks past the stage road's edge, and a few dark-green patches show through the ribbon within 10 m of it (not lifted away by 2 cm more, not the verge's `quiet`; likely grass cards or a drawn ground higher than the collision's); no alpha fade (the ribbon has no alpha). Unverified: driving-height look of the branches, OSM ways cut at 80 m beyond the square edge.
- Side-road mouths cleaned (2026-11-27, `sideroads::settle`, `clip_start`): the dark patches at an oblique mouth (route 68 m) were the drawn ground standing 3-10 cm over the ribbon between its vertices (5 columns, 1 m rows; found by sampling each ribbon triangle against the grid), not grass, the verge or the stage road's edge (`--verge-grass off`, `--road-edge off` changed nothing). `settle` raises each vertex by the most the ground stands over a triangle it belongs to (4-point lattice, twice). The square start left a corner on the verge: the way now starts up to 8 m further back (rows under the stage road, sunk, no collision) and each vertex behind the start stops where its flank meets the stage road's paved strip (`flank_reach`), so the side road's edge runs into the stage road's edge; `sideroads::build` takes the paved `road_line`. Side roads already carry the road look's broken edge; verge grass stays off them (`stub_near`, branches and drives included); no chamfer added. Chevron 0-0.3 km: +72 drawn triangles (292 775 to 292 847), collision unchanged (max cell 46 962). Driving-height and top sheets at 68, 2196, 2635, 2740, 2870 show no floating, z-fight or gap; the village streets (12.65 km), tracks at 6.1-6.9 km and 2.9-3.3 km not re-viewed.
- Yards (`--yards osm|off`, default off; `yards.rs`, `osm::fetch_areas`, 2026-11-27): the ground triangles (collision and the band's verge faces
  with the ground id, never the road's) take a loose surface id by centroid, no geometry added, so creases and steps are the same: tracks
  (`highway=track`, within half the tagged or default 3.5 m width of the way) `Dirt_Hard_Dry` 133 (mu 0.84, 9 mm), `service` ways (drives, 3 m)
  and farmyards and closed ways with an unpaved `surface` tag `Gravel_Fine_Shallow_Dry` 17 (mu 0.90 static, 0.75 kinetic, class 1; ids and mu from
  `tyre-model.md` "The soil's depth"); a `surface` tag on the way decides (gravel/compacted 17, dirt/ground/mud 133, asphalt/paved none), bridges,
  tunnels and paths give none. Ways come from the `highways_*` cache (no new query); areas are one query per 1 km square,
  `<cache>/osm/yards_<E>_<N>.json`. Chevron 0.06-13.55 km: 38 strips and only 2 areas within 40 m of the road; 4356 gravel triangles (10172 m2)
  and 3690 dirt (7614 m2). Junction mouths of tracks are covered by the track's strip (it starts at the OSM node on the road); the
  drivable side roads keep their tarmac stubs. Probe unchanged (creases p99 0.88/0.85 deg, steps p99 0.2 mm), drive finish 901.57 s against 901.6.
  The drawn ground is the same (the ortho shows the yards; checked at 2144, 9300, 9751 m). Not done: ortho-pixel yards, damp and wet ids
  (the ids are the dry ones, as the verges' 113), a gravel detail layer. Farmyard polygons are all gravel, lawn inside them too.
- Pale banks (2026-11-27; TM_chevron km 0.06-0.8, 4.7-5.3, 10.2-10.8): roadside banks rendered whitish. Measured on route 250 m: the graded ground tile left of
  the road is luma 100, neutral (102/102/94; p90 127) against 54 in the video (44/57/30); the grade only touches green, straw, cool and pale-in-band pixels, so
  grey-beige stubble and shoulder photo pixels pass. Not the detail layer (`--ground-detail` off: still pale), not stretch; the renderer's sun on a tilted
  face lifts the pale albedo further (not fixable here). Fix: `bank::paint` (after litter, before verge) takes pixels on slopes 7-20 deg (heights from
  the stage ground at 1 m, +-1 m about the pixel) to dark grass (0.9/1.0/0.6 x luma held in 34-58, 0.9 strength). Route 250 m bank now dark green; flat
  verge strips beside gutters stay pale (widening the verge paint to 2.5 m changed nothing visible, reverted). Shots: `bake/shots-banks/`.
- Near ground darkened (2026-11-27; `ortho::grade`'s last near step, `DARK_GREEN`, `DARK_OTHER`, `BLUE`): measured, not by eye. Ground = rows 580-647 of the
  `video-compare` sheets (about 10 m ahead and less), outside the road corridor (+-4.5 m from the driveline, projected), not the banner or logo, no sky
  (scripts kept in `bake/shots-ground-grade/`, CSV there). Before (49 valid frames, whole stage, `compare` at s = route m): render luma 72 against the video's 41,
  ratio median 1.71 (IQR 1.32-2.10, 6 % within +-15 %). Split by colour: non-green ground rendered 94-123 against 25-37 (3x), green 53-77 against 27-54 (1.6x):
  the grey-beige of stubble, shoulders and margins (ortho class "grey > 100", 23 % of near pixels, graded luma 84; "yellowish" 7 %, 87) was untouched by the
  classes, and graded green (luma 65) is still 1.6x the video. The renderer does not pass albedo through: render luma = about 30 + 0.7 x albedo luma on ground-only
  stages, and the exposure that follows the view's centre lifts everything when the ground goes dark (a global x0.5 of the albedo moved the ground 122 -> 77, x0.25
  -> 46; sky 154 -> 195 when the ground was darkened hard on a ground-only stage), so the albedo goes far under the video's luma. Rule: luma l -> 8 + 0.27 l for green
  pixels, 4 + 0.10 l for the rest (never under min(l, 14), never above l), by `green` weight, and B x0.75 (dark albedo under grey ambient reads blue). Far and vista unchanged;
  litter, bank and verge paints come after and are unchanged. After: ratio median 1.31 (IQR 1.09-1.51), 35 % within +-15 %, 49 % within +-30 %, render luma 56; hue
  R/G 0.97, B/G 0.65 against the video's 0.95/0.66 (before 0.93/0.67). Left: frames where the render's ground is models and paints, not the grade (km 7.5-11.7 understorey
  shrubs, bright mint verge strips beside the road at 10.5, steep banks at 5.75; ratios 1.6-3.4). Cost: exposure lifts the sky +4 % (192 -> 200 against the video's 182)
  and the road strip +16 % (96 -> 111 against 76); the road's look is not retuned. A ground-only build misled the tuning (no models in the meter), calibrate on full pieces.
- Vegetation darkened (2026-11-27; `treeset` `GRADE_CONIFER/BROADLEAF/SHRUB/BRACKEN` and `TINTS` gains): measured on compare-10 (`bake/shots-veg-calibration/vmeasure.py`, CSVs
  there; same camera, per class over the pixels that are sky in neither image): crowns = rows 60-440, roadside = rows 440-575 outside +-5.5 m of the driveline (shrubs,
  hedges, far ground), verge = rows 560-647 between +-2.8 and +-5.5 m. Before (46/55/55 frames), render luma over video luma, median (IQR): crowns 1.51 (1.14-1.92),
  roadside 1.47 (1.15-1.60), verge 1.24 (1.08-1.47). Albedo gains x0.65 -> 1.31/1.28/1.20, x0.36 -> 1.11/1.18/1.22, B channel a further x0.75 -> crowns 1.10
  (0.86-1.57), roadside 1.18 (0.91-1.45), verge 1.27 (1.09-1.62; ground-driven, the exposure lift moves it, grass `GAIN` and cast did nothing measurable, left
  as it was). Overall the gains are 0.37 x the old ones (x0.28 in B): the render does not pass albedo through, the exposure lifts the rest, each halving of albedo
  gave about -8 render luma. Hue (render minus video, R/G, B/G): crowns -0.03/+0.05 before, -0.02/+0.11 after; roadside -0.03/+0.02 before, 0.01/0.07 after:
  the blue is the in-scatter on the far crowns, not albedo (B gain 0.27 -> 0.05 moved B/G only 0.13 -> 0.11), so hue is not reached by the grades. Within +-15 %
  only 31 %/27 %/27 % of the frames: the spread is the scene (trees not where the video's are), not the grade.
- Verge and crown warmth (2026-11-27; grass `GAIN` 0.5 -> 0.25, `verge::MUD`/`LUMA`, `treeset` `TINTS` and `SHADE`): same method and camera as the entry above, fresh full build from staging HEAD as the before (reproduced compare-10's numbers). The grass atlas is not cached (`grass::prototype` is made per build, the bank dedups by content, the viewer's caches key on texels) and `GAIN` reaches the DDS; the pale yellow-mint strips were the tufts and strips themselves (shots `bake/shots-verge-warmth/*-sheet-video-render.jpg`), and `GAIN` x0.5 moved the verge class's render/video luma 1.24 -> 1.11 (IQR 1.07-1.53 -> 0.95-1.34, 40 % within +-15 % against 27 %); the earlier "nothing measurable" tweaks were small ones. Verge paint `LUMA` 38-70 -> 24-46 and `MUD` 0.98/1.0/0.66 -> 0.93/1.0/0.56 alone: 1.27 -> 1.24 (the paint covers only the edge +-1.2 m of the class). Before -> after, median (IQR) luma ratio, dRG/dBG: crowns 1.10 (0.86-1.57) -> 1.14 (0.91-1.59), -0.022/+0.108 -> +0.008/+0.115; shrubs 1.18 (0.91-1.45) -> 1.19 (0.94-1.43), 0.006/0.067 -> 0.008/0.070; verge 1.27 (1.09-1.62) -> 1.11 (0.95-1.34), 0.054/0.048 -> 0.054/0.047. Crown warmth: the crown mean R/G was already -0.022 under the video, so the tints were only warmed by 45 % of a first try that overshot (+0.057): R up, B down at the same luma (e.g. yellow 0.24/0.21/0.05 -> 0.251/0.207/0.0455), `SHADE` 0.48/0.50/0.52 -> 0.498/0.495/0.493. Per-pixel crown R/G p10/p50/p90 render 0.84/1.02/1.21 against video 0.89/1.03/1.15 (before 0.81/1.00/1.17), share above 1.1: 28 % against 21 % (20 % before). Unreached: verge hue R/G +0.05 (the ortho ground beyond the strips, not the paint), crown B/G +0.11 (renderer haze).
- Bare November crowns (2026-11-27; `treeset` `TINTS` weights/`keep`/`twigs`, `grow_twigs`, `kept`): survey of 48 video frames (every ~275 m, route 300-13200) counting broadleaf crowns: roadside and field lines about 49 (27 full, 6 half-leafed, 16 bare), woods 7.4-11.9 km about 66 (31 full, 5 half, 30 bare), hedgerows nearly all full; overall about 50 % full, 10 % half, 40 % bare; full crowns about 40 % dull olive, 40 % yellow(-green), 20 % orange-brown (woods are yellower than the lines). The old `half`/`bare` tints (keep 0.5/0.12, 3-texel blobs) read as full crowns with no branches. Now: weights olive 4, yellow 4, brown 2, half 2, bare 8 (was 2/3/3/2/2); `half` keeps 0.45 and `bare` 0.04 of the leaf texels, in 12-texel tufts (`kept`: fine blobs times a coarse hash 0-2) so a few leaves cluster; `grow_twigs` draws into the cards' atlas, before the grade, forking twigs (depth 4, first length 0.09 of the view, x0.72 per fork, 2 texels wide on the first, then 1) from 2.8 % of the bark texels above each view's lowest leaf (`TWIG_SEEDS`, x`twigs` 1 bare, 0.6 half), kept inside the leaf outline dilated by 4 texels, in bark colour (so the crown's silhouette and the SHADE twin follow). Cards only: drawn triangles 2 764 679 before and after (alpha and colour only, same texture sizes). Near models (within 40-100 m: reduced real trunk and branch mesh plus leaf quads from an atlas of leaf patches) are not changed beyond the leaf thinning; a near bare tree shows the model's own sparse branches. Calibration over 42 frames (whole route, `vmeasure.py` on `video-compare.py` sheets, 33/32 frames with a crown class), render/video luma, median (IQR), dRG/dBG: crowns 1.25 (0.95-1.60) -> 1.25 (0.93-1.61), +0.029/+0.130 -> +0.027/+0.143; shrubs and verge unchanged (1.18 -> 1.17, 1.16 -> 1.14); per-pixel crown R/G p10/p50/p90 render 0.82/1.02/1.21 -> 0.82/1.01/1.18 against video 0.84/1.00/1.14, share above 1.1 28 % -> 23 % (video 18 %). The whole-route set sits higher than the 1.10 of the km 9.8-10.8 set above (more open-field frames); the change leaves it where it was. Shots `bake/shots-bare/bare-NNNNN.jpg` (video, before, after; 11600, 10250, 10900, 12300, 12000, 9100 show it best). Unverified: frame time, a near-range bare tree's look, the tuft look in the game's own lighting.
- Leaf fall (2026-11-27, `leaffall.rs`, hook after `verge::paint` in the ring-0 loop): video frames every 50 m, 7500-13250 (24 frames, lower 55-93 % of the frame, pixels R/G > 1.22, G/B > 1.25, luma > 35): a copper carpet in 11 of them, patchy, mostly on the cut banks above the verge and a few metres past it (the strip next to the asphalt is often green grass), right (uphill) side at 9500, 9750, 10000, 10250, 10750, 11000, left at 8500, 12000; wood stretches only (none at 3000, 5000, 9000 open stretches); carpet pixels rgb about 83-100/64-75/35-45, luma 63-78 (ground without it 40-70), R/G 1.3, B/G 0.55. Asphalt-edge leaves are sparse in the video, so the road texture (`litter` 0.9 in the woods) is unchanged. Paint: from 0.3 m inside the paved edge to `REACH` 9 m out, under `Crowns::weights` (grown `bank::GROW`), world-space value noise (patches 3 m, drifts 0.8 m, leaves 10 cm) picks leaves, coverage `COVER` 0.8 full to 3 m, fading to 0 at 9 m; leaf colour copper `[1.5 0.95 0.2]` to brown `[1.3 0.9 0.3]` times `LUMA` 16 x 0.55-1.45 (the render's floor is about 55 + 1.3 x photo luma: 44 gave 112 on the bank, 20 gave 82). Piece km 7.6-12.3, right bank region mean (video / before / after): R/G 1.23 / 1.05 / 1.17 at 10000, 1.23 / 1.05 / 1.10 at 9500, 1.06 / 1.08 / 1.27 at 10250; luma 58 / 73 / 77 (10000), 49 / 60 / 61 (9500), 34 / 72 / 73 (10250), luma ratio over the region about 1.3 and not moved by the paint (the bank under it was already bright). Shots `bake/shots-leaf/leaf-NNNNN.jpg` (video, before, after). Drawn photo only. Not done: the verge strip within 2 m of the edge in the woods stays green where the crowns do not reach it; leaves on the asphalt.
- Banks in the woods (2026-11-27, `bank.rs`, `litter::Crowns::weights`): the pale yellow-green slabs were `bank::paint` itself, found by toggling builds (km 9.6-10.4 piece, 10.0-10.25 km camera): without the bank paint the bank is dark brown and mottled; the grass strips, the litter and the ground detail layer changed it little (no grass or detail toggle removed the slab). The paint's luminance clamp 34-58 lifted the shaded ortho under trees and flattened its mottle, with a green-yellow hue. Fix: the pixel's own luminance is compressed softly (`max * tanh(l / max)`, floor 6) with `max` 24 open and 15 under the woods' crowns (`wood_trees`, grown 4 m, `bank::GROW`), hue `GRASS` 0.9/1.0/0.3 open and `EARTH` 1.12/0.92/0.3 (the litter's) in the woods, blue cut for the renderer's haze. Colour only: collision, mesh and the near terrain are untouched (no probe or drive needed). Bank pixels = the near ground's slopes over 12.6 deg seen in the render (a build with them painted magenta), the same pixels in the video, 25 frames (route 3000-3100, 7550-7950, 9550-10450, 12050-13450), full stage: render/video luma median (IQR) 2.24 (1.87-3.05) -> 1.48 (1.19-1.95), pooled 1.93 -> 1.27 (video 54, render 105 -> 69); wooded frames 7650-10150 2.0-2.7 -> 1.05-1.48; pooled R/G video 1.036, render 0.985 -> 1.001, B/G video 0.648, render 0.709 -> 0.744 (haze). Not reached: the render's floor is about 60 at the darkest paint (lighting and in-scatter; 38/26 -> 24/15 moved the pooled 76 -> 69), and in the frames with a hedge in the video where our bank is open (12250, 13450) the mask pixels are not the same thing. Not done: grass cards off steep banks (toggled off, little change), a smoother bank mesh (the faces are the 1 m terrain's; drawn-only change left). Shots `bake/shots-banks/banks-sheet-N-video-before-after.jpg` (video, before, after).
- Pale verges (2026-11-26): the ortho. Ablation on km 0.8-1.4 at the same camera: without `--ortho` no pale strip; without `--road-texture` or
  `--ground-detail` it stays. The photo's shoulder is sunlit gravel beside the strip: pixels 1-2 m past the paved edge luma 150-190, chroma under
  0.05, a cool cast (188/188/187, 175/176/180), 13 % pale (luma over 150, chroma under 0.2) in the first 0.5 m against 4 % 2 m out, 35 % on the road
  itself; the road gets x 0.65 and a dark edge, the shoulder nothing, and `november` left it (shade needs luma under 170, straw a yellow cast).
  Yards and drives in front of houses are the same pixels. Fix: `ortho::november` damps pale colourless pixels by the road's factor
  (`road::DAMP`, `pale` weight from chroma under 0.05-0.16 and luma 95-140) and warms them towards gravel. Not the road texture's alpha edge, not the detail's gain.
- Tree variety: models now `fir_tree_01` a-c and `pine_tree_01` a-c (conifers), `tree_small_02` and `jacaranda_tree` (broadleaves), all
  Poly Haven CC0, kept in `rerbr-tracks/assets/polyhaven` with SOURCE.json (`island_tree_02/03` were tried and dropped: 2.6-3.4 m models
  enlarged 8-10x show flat trunks and giant leaves; Poly Haven has no birch). Broadleaves come in four pre-graded prototypes per model
  (`TINTS`: olive, yellow, orange-brown and a bare one that keeps 22 % of the leaf texels; weights 3:3:3:1; bark set to grey-brown): per-tree
  tint needs one material per variant (no per-instance colour in the writer), so km 7.8-8.8 Textures.zip 16 to 33 MB and the whole stage
  33 to 51 MB (Objects.zip +2). A stand shares a colour: 60 % of trees take their 40 m cell's tint, the rest their own. Crown base: the models'
  foliage starts at 0.2-0.54 of their height (`crown_base` in the cache json, 2nd percentile of the cut-out vertices) while the LiDAR height is
  the whole tree, so the bole was too long; a tree is now enlarged by `(1 - start) / (1 - base)` and sunk until its top is at the LiDAR height,
  the foliage starting at 0.3 of the tree (broadleaf) or 0.12 (conifer, `CROWN_START`); width follows the crown as before, range now
  0.5-1.5. Whole stage 1 908 974 drawn triangles (as before); frame statistics, TM_chevron to this build: 1.55 M to 1.56 M (400), 2.18 to
  2.28 M (2400), 1.25 to 1.25 M (5000), 1.80 to 2.21 M (8400; TM_chevron was built from an older tree set), drawn only 1.3-1.5 to 1.9-2.4 ms
  (draws 1145 to 1606 at 400: more materials). Shots: yellow, orange and olive broadleaves, spruce and pine stands, crowns to
  mid-height; the video's forest is still denser and duller (the render's sun is bright, the video's sky overcast).

- Forest density and darkness (2026-11-27; km 7.5-11.75, 15 blocks of 250 m with canopy >= 50 %): the CHM (class 4 >= 3 m) covers 80-90 % of a forest block and the
  old crowns (disc of equal area to the watershed region) only 62 % of that canopy (96 stems a ha a block, 80 over the corridor): discs do not tile regions.
  `trees::detect` now draws crowns 1.15x the equal-area radius (`CROWN_GROW`) and fills the canopy no crown reaches (`fill: true` in the json, `Canopy::cover`
  logs `block ...: canopy %, % under crowns` per block): tallest uncovered CHM pixel first, a tree of that pixel's height, radius 0.2 h (broadleaf, 2-4 m) or
  0.12 h (conifer, 1.5-2.8 m), spacing 1.9 radii, kind by the same ground share within 2 m, none on a crown's lower flank (CHM under 0.4 of the tree it climbs to) or
  over a roof. Result: 90 % of the canopy under crowns, 224 stems a ha per forest block (up to 500 in the densest), whole stage 16 387 -> 39 910 trees
  (27 k fills; 99 a ha over the corridor against 40). Spruce plantations are not separated (a conifer's window is the broadleaf's; fills give the density,
  not regular rows). Not done: understory trees found under crowns from the lower class-4 returns.
  Cause of the bright forest: not the card atlases' brightness 1 alone: the renderer's sun roughly doubles an albedo, and the tints were light (orange and
  yellow at 1.05-1.1, litter at 1.25 of the photo's luminance: the banks showed cream). Fix in the build only: tints olive/yellow/brown 0.48-0.78 gains,
  weights 5:2:1:1, conifers x0.34-0.42, shrubs x0.38-0.44; a darker twin (`SHADE`, x0.55-0.6; `!dark` prototypes) for fill trees and trees with 14 or more trees
  in the 3 x 3 cells of 10 m about them (`stand_density`): twice the tree materials; `ortho::november` litter [0.92 0.82 0.5] x luma (lift 1.15) and a soil term
  (warm, mid-bright pixels to litter x0.55). Non-sky luma of the render against the video at 7750/9000: 81/88 against 51/56 before the grade of shade, the open 8500: 93 against 99.
  Grassy banks beyond km 10 stay mint (they are green in the ortho, not litter).
- Triangles of the dense forest: near models are only drawn within `NEAR_REACH` 20 m of the line (fill trees 6 m; `Models::place`'s `near`, a cards-only twin `<key>~cards`),
  beyond only cards (the renderer counts every instance of a visible cell, and the corridor holds trees to 150 m). Whole stage 1 946 k -> 2 133 k drawn
  (cards 604 k); frame statistics (TM_chevron -> now): 400 1.56 -> 1.63 M, 7750 4.30 -> 4.77 M, 8500 3.02 -> 3.61 M, 9750 2.26 -> 1.72 M, 10250 2.42 -> 1.53 M,
  11000 2.56 -> 1.08 M; drawn only 3.39 / 4.34 / 4.26 / 3.68 / 3.07 ms (400, 7700, 8450, 9700, 10700) against 2.78 / 4.19 / 3.31 / 3.42 / 3.03.
- Barriers (`osm::fetch_barriers`, `barriers`; `build --barriers osm`, 2026-11-26): OSM `barrier=wall|retaining_wall|city_wall|fence|hedge|guard_rail`
  ways within 120 m of the route, one Overpass query per 1 km square kept as `<cache>/osm/barriers_<E>_<N>.json` (buildings' files untouched).
  Chevron's OSM holds almost none: 31 ways (3 walls, 9 fences, 19 hedges, 0 guard rails), 8 within 15 m: the cemetery wall at 0.2-0.3 km (3
  ways, 2-4 m from the line, left out of the fitted strip by up to 2 m: points up to 2 m inside the strip are moved out to 0.3 m, deeper ones
  dropped) and one fence at 12.45 km; the video's wire fences and the 8.5 km guard rail are not mapped. Walls are strips (OSM `height`, else
  the lower quartile of the shrubs they replace, 0.8-2 m, else 1.2 m; retaining 1.5, city 2), fences posts every 2.5 m with three ribbons, guard
  rails posts and a 0.3 m beam at 0.55 m; walls and guard rails within 15 m collide (ground id), posts and wires not. Shrubs within 2.5 m of a
  wall or fence way are dropped (177 on Chevron; 1 m left the hedge standing: the fit puts walls 1-2 m off), a shrub every 1.2 m is added along
  hedge ways 3-60 m from the line where none stands (265). Whole stage: +7.8 k drawn triangles (1.9363 M), probe and autopilot unchanged
  (finish 901.632 s, creases p99 0.88/0.85 deg). Walls are one flat stone colour, unlit-looking from the road; no texture yet.
- Buildings (`osm`, `buildings`; `build --buildings osm|osm+lidar --lidar DIR [--building-reach M]`, 2026-11-26): OSM ways and
  single-outer relations tagged `building` from Overpass (GET, User-Agent `rerbr-track-maker`, 1 km squares of the stage frame within the
  reach, default 200 m = the ground's reach; kept as `<cache>/osm/buildings_<E>_<N>.json`, retried on 502; ODbL credit in the
  stage's comment and `tm-build.json`). Heights and roofs from the class 1 returns inside each footprint (kept within the reach
  of the line; class 2 near the footprints only for a ground check): the stage's ground is the LiDAR's (median class 2 minus
  stage ground +0.00 m over 352 buildings). Roof fit per footprint: `z = top - k|d - c|` over each axis of the least rectangle (ridge
  offset c searched +-0.25 of the half width), gabled when its residual is under 0.6 of a flat roof's, slope 0.12-1.6 and
  ridge over eaves 0.8 m; else flat at the median. Under 6 returns or 0.15 per m2: OSM `height`/`building:levels`/`roof:shape`, else
  3 m (under 60 m2) or 5.2 m, gabled when long. Walls: feet 0.5 m under the bare ground at every point (3 m steps),
  tops on the roof (gable ends peak). Drawn in one palette texture (6 roof tints x 16 lightnesses, 24 wall colours; roof from the
  ortho's mean inside the footprint, 0.75 x lightness, half chroma: snapping the sky-tinted blue-grey of metal roofs to an RGB cube
  gave teal and navy), one mesh per 128 m cell, LOD to 1500 m. Walls and roofs of buildings with a point within 30 m of the
  line collide (ground surface id). A footprint within half the road's width + 1 m of the line is dropped (OSM and the fitted road disagree).
  `osm+lidar` adds rectangles for class 1 clusters beyond 3 m of every footprint (1 m cells with 3+ returns, 2.2-25 m over
  ground, 16+ cells, filling 0.55 of their least rectangle; walls take the colour seen from above): these are mostly sheds
  and silage-bale stacks. Trees and shrubs within 1.5 m of a footprint are dropped at build time. Whole stage (0.06-13.55 km): 306 OSM
  footprints, 293 drawn (14 dropped for the road), 60 clusters of which 59 drawn, 352 buildings (210 gabled, 142 flat, 14 of default
  height), 110 colliding, 14 776 triangles (1 908 974 to 1 922 646 drawn); 138 trees and shrubs dropped; collision cells largest
  38 673 corners. Autopilot (`--car 2 --top-speed 25`) finishes in 901.4 s as before; probe creases p99 0.88/0.85 deg as before.
  Look (2026-11-26, `--ground-detail DIR` also supplies it): the palette stays the colour; four CC0 Poly Haven photos (`rustic_stone_wall_02`
  Amal Kumar, `red_brick_03` Rob Tuytel, `roof_slates_02` Rob Tuytel, `corrugated_iron` J. van Heerden/D. Savva; 1k) are `ReRbrLayerUv`
  luminance gains (detail.rs `surfaces`) chosen per vertex by weights: houses stone walls (brick on the palette's brick colour) and slate
  roof, sheds metal on both. Walls tile in metres along and up (2.5 m stone, 1.5 m brick), roofs along the ridge and down the slope.
  Shed = OSM `shed/barn/farm_auxiliary/stable/industrial/garage...`, `yes` under 20 or over 350 m2, every LiDAR cluster; house = the
  house tags, or `yes` of 20-350 m2. Windows (houses within 150 m of the line): a 1.0 x 1.4 m white frame with a dark pane every 3 m of
  a wall 4.5 m+ long, a row per 2.8 m floor while the roof's eave clears it (drawn only, +10 k triangles: buildings 24 904, stage 1 937 970
  drawn). Bridge decks use the stone layer (slab and parapets; coping not modelled, no railing: the video frames do not show it clearly).
  Textures.zip 54.9 to 57.7 MB. Compared in the onboard frames at 7.0 and 12.7 km: stone and slate read, windows are small dark panes.
  Not done: courtyards (relation inner rings), hip roofs, eave overhang, chimneys, hay bales as such, buildings past
  the ground's 150-200 m (vista terrain differs from the DEM there by up to a metre: the plinth covers some).

- Near structures (`barriers::block`, `buildings::{eaves,chimney}`, 2026-11-27): survey of `bake/compare-4` (structures within 30 m: 250 m cemetery wall with
  stone gate pillars and iron gate, 1.75 km sheds and bales, 2.75 km white rendered house with porch, 3.25-3.75 km stone house and wall, 4.0 km dark rubble-stone terrace
  with red brick quoins and a stone house with dormers, 6.75-7.0 km grey rendered house, stone house, chimneys, 9.25 km long building, 12.25-13.0 km rendered and stone
  houses behind hedges). Render before: OSM walls were one flat tan colour with constant UV (plain box at 250 m); houses were light tan, no eaves, chimneys or doors.
  Now: (1) walls tile `rustic_stone_wall_02` (their own `bwalls` material over a dark colour [0.25 0.24 0.22], metres along and up, `write_photo_layers`, shared
  with the buildings), with a 0.1 m coping 0.06 m wider each side, piers every 8 m and a gate pillar with cap at each end of a wall of 6 m+ that no other wall meets;
  (2) houses within 150 m of the line (`with_windows`): gabled roofs reach 0.3 m past the walls with an underside, a 0.55 m chimney on the ridge a quarter of its
  length from one end, a sill under each window, one door (1.0 x 2.1 m) at the middle of the longest wall's ground row; stone wall colours x0.72 (video's schist is
  dark), the five render colours (beige, white, grey) stretch the stone photo 25x so it reads as a mottled plaster; a gabled, house-sized (40-350 m2) LiDAR-only cluster
  is a house, not a shed. Collision unchanged (walls' prisms; roofs' eaves not added to it). Whole stage 0.06-13.55 km: 2 165 190 drawn triangles (buildings 37 522, was 24 904;
  barriers 9 080), 276 wall collision as before. Shots `bake/shots-structures/` (before-d*, after-d*): 250 m reads as the cemetery wall. Not done: the iron gate
  and railing between pillars, stepped coping, brick quoins, rubble stone darker than the photo's, door steps and porches, hip roofs, dormers; sheds are still plain boxes.
- Houses, sheds and poles against the video (`buildings`, `lines`, 2026-11-27): audit of `bake/compare-15` (15 building spots: 250, 1750, 2750, 3750, 4000, 4250, 6000, 6750, 7000,
  9250, 12500, 12750 and the sheds at 1750, 7000, 12500; 10 pole spots: 4000, 6000, 6750, 7000, 12500, 12750 and four more). Causes: (1) roofs were pale blue-grey (luma 180 at 4000 against
  the video's slate 57-72) because the colour was the sunlit, sky-tinted ortho mean x0.75 lightness; (2) sheds took a random house wall colour (tan) or the ortho's roof colour for
  walls, with no gate; (3) stone walls rendered 98-116 against the video's 76; (4) poles were 0.34 m across at the foot (`FOOT` 0.17 was a radius), in `POLE_COLOUR`
  [0.40 0.36 0.32] (the fence-post colour before it was darkened), no insulators, no concrete poles. Now: roofs of houses are the slate swatch (tint row 1, column 0), terracotta only
  where the ortho is red (r > 1.3 b, r > 90), roofs of sheds a fibre-cement grey (column 1); render luma 71 against 60-72. Sheds' walls hash the id into six claddings
  (dark green 25 %, grey 20 %, brown 15 %, cream 10 %, dark grey 20 %, grey-green 10 %, albedo 44-124, the render comes out about x1.2) on the corrugated layer, an OSM shed within 150 m has a dark
  3.6 x 3.2 m gate in the middle of its longest wall (`GATE`). `STONE_GAIN` 0.72 -> 0.48 (render 84 against 76) and rendered colours x0.7 (`RENDER_GAIN`; the video's grey render is luma
  60-65); two in five stone houses get a 0.18 m brick surround behind each window frame (`SURROUND`). Poles: radius 0.11 -> 0.07 m (0.22 m at the foot), cross-arm 0.04 m,
  an insulator (radius 0.035, 0.14 m) under each outer wire and on the top, wires 0.016 m, wood `UTILITY_POLE_COLOUR` [0.20 0.18 0.16]; one pole in four (hash of its coordinates) is concrete
  (0.28 m at the foot, 0.18 at the top, [0.22 0.22 0.21], `Drawn::concrete`, piece `cpole`). Pole collision follows the thinner shaft. Whole stage 0.06-13.55 km: buildings 38 918 triangles
  (was 37 522), poles, pylon and wires 15 356 (insulators 6 k), probe creases p99 0.74/0.74 deg, steps p99 0.2 mm, over 2 mm 0/km, fullest cell 55 389, autopilot finish 901.7 s (all as before). Shots `bake/shots-buildings/` (before-/after-dNNNNN at 12 spots). Not done: dormers and roof windows, hip roofs, garden walls beyond the OSM ones, porches, farm
  silos, per-building wall colour from the ortho (the sunlit imagery gave no usable colour for the overcast video), the video's grey rendered walls are still the stone photo
  stretched; the sheds' haze in the distance (fog) is the viewer's. Unverified: the game's own lighting, the lilac cast of grey sheds (sky ambient on vertical faces).
- Roadside props (`props`, `build --props osm|FILE.json`, `osm::fetch_furniture`, 2026-11-27): survey of the onboard video (136 frames, one per 100 m, plus
  close-ups; `bake/props-survey/`): Chevron is sparse. Seen: small white village boards and give-way signs (blue plate), warning triangles (about 5), small
  yellow signs, white marker posts, lamps on poles in villages (about 6: 0.1, 5.0, 6.6, 7.0, 12.9-13.3 km), a wooden bench, yellow-painted guard rails
  (5.8, 8.5, 10.9 km; not in OSM), log stacks, and red/white chevron boards at only three places (about 7.86, 8.48 and 9.7 km; none at the other tight
  bends checked: 1.7, 2.4, 3.9, 7.5, 8.2, 8.7, 11.5, 12.2, 12.6 km, so "every bend under 20 m" is wrong). No straw bales, tyre stacks or anti-cut furniture at
  any of the six ANTI-CUT spots (only thin stakes near 4.85 km), so none is made. OSM nodes (one query per 1 km square within 40 m,
  `<cache>/osm/furniture_<E>_<N>.json`): 15 within 40 m of the route: 8 `traffic_sign=city_limit`, 3 `give_way`, 1 `stop`, 2 benches; no `street_lamp`, post boxes
  or bollards. Placed 6 boards, 1 give way, 1 stop, 2 benches (the rest stand on side-road mouths and are dropped). Drawn as flat-colour parts (no textures, no
  game files): board 0.9 x 0.6 m with black rim on a 2.3 m post, red triangle or octagon on a 2.2 m post, back plate grey, bench box, chevron = red 0.8 x 0.5 m plate with
  a white arrow on two posts. Chevrons come from `--props` JSON `{"chevrons":[{"s":ROUTE_M,"turn":"right"}]}` (read off the video; `bake/props-chevron.json`: 7860,
  8470, 9715, all right turns), put on the outside, facing the driver 20 m back. Lamp heads (arm and box) go on LiDAR poles within 15 m of the road with 4+ buildings
  within 35 m: only 2 (the poles file has none in most villages; the video's lamps are mostly not in it). Every prop is moved out to 1 m beyond the paved strip (the clearance
  field is not a true distance: up to 8 settle steps, else dropped; one step left posts 1.1-1.9 m from the driveline and the autopilot lost 8 s hitting one). Posts, benches
  and boxes within 15 m of the road collide on the ground surface id, boards do not. Whole stage: +262 triangles (2 136 876 drawn), 244 collision; probe creases p99
  0.88/0.85, autopilot 901.56 s, widest off 3.4 m (unchanged). Compare shots `bake/shots-props/`: boards read as in the video at 2.0 and 2.3 km, chevron at 8.45 km
  on the outside of the bend; the 9.7 km one is further ahead than the video's (about 15 m). Not done: warning triangles, speed signs, marker posts, log stacks (guard rails: see the next entry).
- Roadside signs, marker posts, lamp posts and log stacks (`--props FILE.json` arrays `signs`, `markers`, `lamps`, `logs`, `props::parse`, `Listed`, 2026-11-27): second survey of
  every 50 m frame (`reference/frames50`, 273 frames in 3x2 sheets), local list `bake/props-full.json` (never committed; keeps the `chevrons` array): 23 signs (5 red-rimmed warning
  triangles at 125, 7365, 9120, 9465, 11420 m, 2 yellow diamonds, 3 small yellow plates, 7 small white plates, 3 blue plates, 3 round regulatory plates: 70 km/h at 8885, 7.5 t at 11470),
  12 lamp posts (0.12-0.19, 5.0, 6.6-7.0, 12.9-13.2 km), 5 log stacks (0.07, 2.5, 11.9, 12.2 km), 3 more chevrons on the 9.6-9.8 km hairpin. Marker posts: only orange/white stakes at 4.3 km
  could be read (one run of 4, low confidence); the video shows no clear Belgian delineator runs. Positions are read off 50 m frames (side, offset from the paved edge, route m about +-15 m
  for far plates), the symbols are guesses. Entry format: `{"signs":[{"s","side","off","kind":"warning|diamond|round|rect","plate":"white|blue|yellow","symbol":"bend|bar|none"}],
  "markers":[{"from","to","side","spacing","off"}],"lamps":[{"s","side","off"}],"logs":[{"s","side","off","len"}]}`. Drawn flat-colour: sign plate on a grey 2.1 m post (triangle: red rim, white face, black
  bar or bend stripe; round: red-rimmed white or white-rimmed blue; diamond/rect: black rim), marker post 1 m white box with black band and red reflector, 6 m pole with a 1.3 m arm and
  head, log stack (brown box 2.5 m deep, 1.4 m high, rows of tan hexagon ends on the road face). Every item stands at least 1 m (logs 2.55 m) off the paved strip by the stepping-out search
  the chevrons use; posts, poles and logs within 15 m of the road collide. Whole stage: 6 boards + 1 give way + 1 stop + 2 benches + 6 chevrons + 2 lamp heads + 44 listed items,
  2 226 prop triangles (was 262), 964 collision (was 244), 2 764 679 drawn in all, fullest cell 55 389, probe creases p99 0.74/0.74, autopilot 901.71 s (baseline 901.7), widest off 3.5 m.
  Shots `bake/shots-signs/` (9.1 km triangle reads as in the video; at 6.6, 7.3 and 12.15 km the understorey and hedges hide the lamp, plate and logs: the shrubs are not cleared around props).
  Not done: symbols (children, bump, junction are all a bar), speed figures, name boards' text, mailboxes, hand lamps may double a poles-file lamp head, logs 12.17 km lie behind hedge not on the verge.
- Round bale stacks (`--props` array `bales`: `s`, `side`, `off`, `count`, `layout` row|pyramid, `wrap` white|green|black|straw, `props::Bales`, 2026-11-27): survey of all 273 frames
  (`reference/frames50`): only one stack of pale-green/white wrapped bales, right side at about 1.73-1.79 km (3-4 layers high, a long wall along the road starting about 12 m ahead of the
  1750 frame, 4-8 m off the road); nothing else within 40 m of the road in the 0-12.95 km frames read at thumbnail size (13.0-13.6 km not looked at), no straw bales, no trailer. Listed
  two pyramids (10 and 21 bales, `bake/props-full.json`, local; backup `props-full.bak.json`). A bale is a 1.2 m, 12-sided cylinder lying on its side (row: axes along the road;
  pyramid: axes towards the road, each layer a bale fewer, 0.87 of a bale higher), flat wrap colour and darker end faces, 48 triangles, settled 5 cm into the ground under its own centre;
  a box collider per bale (10 triangles) within 15 m of the road, centres at least 2.6 m off the strip. Whole stage: 31 bales add 1 488 triangles (2 226 to 3 714 prop) and 310
  collision (964 to 1 274); fullest cell 55 389, probe creases p99 0.74/0.74. Shots `bake/shots-bales/` (1.73 km reads as a stack; the real one is lower and longer).
  Not done: the real wall is 3 layers over about 40 m (a pyramid stands too tall and narrow), rectangular wrapped bales, fence posts and the hedge hiding the stack from the road.
- Guard rails the OSM lacks (`build --guardrails FILE.json`, `barriers::Rail`, 2026-11-27): LiDAR detection does not work, so they are a hand list read off the onboard
  video: `{"guardrails":[{"from":ROUTE_M,"to":ROUTE_M,"side":"left|right","yellow":true}]}` (`bake/guardrails-chevron.json`, local). Evidence against detection (class 0/2
  returns of km 5.5-6.0 and 8.4-8.6 in route-aligned slices, ground = class 2): the cloud holds no thin line 0.4-0.9 m over the verge at either rail; the verge's grass is class 0 at
  0-0.8 m and the rail's beam is lost in it; the only linear feature at 5.66-5.86 km is the road cut's top edge on the opposite (left) side, a false positive. Video (frames every 5-15 m
  by `reference/alignment.json`; a rail shows 8-20 m ahead of its frame number): 5.66-5.795 km right, dull yellow/tan W-beam on posts (confirmed); 8.492-8.527 km left, outside the
  right-hand bend, galvanised grey (confirmed); 10.9 km: none (rock face and a kerb at 10.85-10.93; the survey's "yellow rail" was wrong); possible short grey rails at the left edge at
  about 10.45 and 10.55 km, too small to read, not listed. Each rail is the driveline's stations between its ends stepped out sideways until 1.2 m outside the paved strip, drawn with
  `barriers::build` (posts every 4 m, beam 0.55-0.85 m, `YELLOW_RAIL_COLOUR` for yellow), colliding within 15 m of the road on the ground surface id.
- Pasture fences the OSM lacks (`build --fences FILE.json`, `barriers::Fence`, `fence_lines`, `pasture`, 2026-11-27): a hand list like the guard rails,
  `{"fences":[{"from":ROUTE_M,"to":ROUTE_M,"side":"left|right","posts":"wood|concrete"}]}` (`bake/fences-chevron.json`, local). Read off `reference/frames50` (273 frames, contact
  sheets of 16, thumbnails only): 15 runs, 1250 m, all wood (no concrete seen), each the first to the last frame showing posts plus 25 m: left 0.175-0.325, 3.775-3.825, 4.425-4.525,
  11.925-11.975, 12.425-12.525, 13.175-13.225 km; right 0.975-1.025, 4.825-4.925, 5.175-5.275, 5.825-5.925, 11.425-11.475, 12.325-12.425, 12.875-12.925, 13.025-13.075, 13.225-13.375 km.
  Low confidence on the single-frame runs (thumbnails too small to be sure; the 12.35 and 0.25 km ones match the video in `bake/shots-fences/`). Line as the rails (1.2 m outside the paved strip,
  `side_line`); posts every 3.5 m or a little less, 1.2 m, 0.09 m square (concrete 0.1 m, light grey), wires 1.2 cm at 0.4, 0.75 and 1.1 m; no post within 6 m of a side-road stub (and no wire to it);
  posts within 15 m of the driveline collide on the ground id, wires never. Build: 15 fences 1213 m, 12088 triangles, 2184 collision, stage 2.178 M drawn; probe creases p99 0.88/0.85, autopilot finish 901.566 s (unchanged).
- OSM roads (`--osm-roads guide|off`, default off; `osm::fetch_highways`, `osmroads`, `sideroads`, `osm-check`, 2026-11-27): every `highway` way within 80 m
  of the route (one Overpass query per 1 km square, `<cache>/osm/highways_<E>_<N>.json`; Chevron 513 ways, 2.5 MB all). `osm-check` matches the line to
  the way it follows (within 10 m and 30 deg, sticky) every 5 m: raw route against OSM |off| p50 0.61 / p90 1.78 m, fitted line 0.66 / 2.38 (max 4.9),
  LiDAR paved middle against the fitted line 0.62 / 2.37, OSM against the paved middle 0.32 / 1.37 (n 2201): OSM follows the asphalt better than the
  bench fit does, and the fit is the part that sits off both. Over the ortho (`scripts/osm-overlay.py`, `bake/shots-osm-roads/`) the fitted line lies on
  the road at 2640, 6835, 7490, 9410 and 13075 m and OSM 1-3 m beside it (in trees at 7490); OSM is closer only at 3805 m (fit on the road's edge,
  1.5 m off), so the line is never moved onto OSM. Not adopted: (b) junction corners: at 2.64 km OSM is the same Y (two nodes 17 m apart, the traced
  tip overshoots into the south-west arm's mouth, which is tarmac), at 8.81 km OSM's corner is a two-segment step 3-5 m off the road, at 12.7 km its
  residential way runs through a building. Adopted behind the flag: (a) the paved strips (`assist`): a strip whose middle is over 2.5 m from the way
  mapped there is dropped (177 on the whole stage; canopy and yards), a station without one takes the way's centre line smoothed over five stations
  at the median width (1437 filled: found 81 % to 99 %, paved width p10/p50/p90 3.9/5.4/7.2 to 4.0/5.3/6.6 m); (c) across a side road's mouth each edge on
  its side is held to the line between the edges before and after it (+0.4 m; 36 stations, half the side road's width + 3 m either side). (d) Tags:
  OSM's two bridge ways (916773019 at 2680-2705 m, 342138355 at 9450-9475 m, layer 1) match our decks (2674-2708, 9444-9475 m); all 18 followed ways with
  a surface say asphalt or paved (no gravel stretch drawn as tarmac), none has `width` (paved p50 by class: secondary 6.2, tertiary 5.2, residential 6.5,
  unclassified 4.8, paved-tagged unclassified 3.2 m).
  Side roads (`osmroads::stubs`, `side_roads`, `sideroads::build`): a drivable way (not `service=driveway|parking_aisle`, not private, `track` only
  when paved) that comes within 12 m of the line, leaves it (3.5 m within 25 m of its foot) at over 30 deg and does not run back along it is a stub of
  45 m after the stage road's paved edge (OSM ways are cut at junction nodes, so the arm is found from the node nearest the line, even when the traced
  tip overshoots it). Width: the OSM tag, else the median of the point cloud's strips beyond the mouth (3 or more found; at most the class's usual
  width + 1.5 m: yards inflate it), else secondary 6 / tertiary 5 / unclassified, residential 4.5 / service 3.5 / track 3 m; middle offset
  clamped to 1 m. Drawn as the road ribbon on the stage's collision surface (2 cm over, the first metre sunk under the stage ribbon; 1.5 m wider each
  side at the mouth over 8 m, narrowing by half over the last 10 m); collision: the same strip on the road surface id 1 cm over the surface in its middle
  columns and on it at the edges (no step), starting at the stage road's edge; trees and shrubs within half the width + 1.5 m are dropped; none within
  8 m of a bridge deck. Chevron: 17 stubs (3 residential, 2 secondary, 2 tertiary, 2 track, 8 unclassified). Probe and drive, whole stage (base to guide): creases p99 0.88/0.85 to 0.88/0.85 deg, steps p99 0.2 mm both, stacked 0.79/0.33 to 0.79/0.34 %, autopilot 901.63 to
  901.56 s, widest off 3.3 to 3.4 m at 2.646 km (sampled every 500 steps). `--osm-roads paved` and `sideroads` do the two parts apart. Unverified: the stubs' far ends (cut, narrowed, no
  fade), look in the game, the side roads' ortho colour (tan photo road next to grey ribbon), OSM outside Wallonia.

### Edits (`--edits FILE.json`)

`rbr_stage_edits::Edits` (written by the viewer's edit mode) is applied by the build (`edits.rs`; the build stays the only way into the stage). Positions are
map metres (e, n), the frame of the route, `TreePlacement` and `props::Spec`; the stage's physics frame is (e - origin[0], n - origin[1]). Placed props
(`props::Spec { exact: true }`) stand exactly at (e, n), settled on the ground, with no move off the paved strip and none dropped for standing on it; a warning
line names each whose footprint (centre, corners, edge middles) is within 0.5 m of the strip or on it. Collision as the same kind of generated prop (within 15 m
of the road). Mapping: sign shape warning/diamond/round/rect to Triangle/Diamond/Round/Rect, plate to Tint, symbol bar/bend/none to Bar/Slash/None; chevron
`right`, marker, lamp to LampPost, logs `len` (1-12), bales, bench/bollard/post_box/waste_basket to Furniture. `yaw` (degrees clockwise from north) is the
compass heading the front faces, so `face = [sin yaw, cos yaw]` (east, north): signs, chevrons, markers and furniture look along it; a lamp post's arm and head
reach along it; a log stack's cut ends face it; a bale row lies across it, a pyramid's bales point along it. Removal discs (centre inside the radius):
trees and shrubs (every source: LiDAR, understorey, hedge fill, barrier shrubs) in `cli.rs` after the last tree filter, so the verge grass's roughness sees
the result; grass strips and tufts by their centre; generated props (OSM nodes, chevrons, listed signs, lamps, logs, bales, pole lamp heads) before the
edits' own are added. Build lines: counts placed per kind and dropped per class; `tm-build.json` gains `"edits": {"file", "props", "removed": {trees, shrubs,
grass, props}}` only with the flag (without it the piece build 9.5-9.9 km is byte-identical, sha256 of every file).
Line removal (2026-11-27, `edits::clip_line`): a `remove` disc whose `what` lists `fences`, `walls` or `guardrails` (not in the default `what`, so old files are unchanged) cuts the generated OSM/PICC ways and the `--fences`/`--guardrails` lists where they pass through it (tested every 0.25 m, pieces under 2 points go); example `{"e": 1000, "n": 2000, "r": 12, "what": ["walls"]}`; hedges and the edits' own fences and walls are not cut.
Evidence (piece 9.5-9.9 km, 15 props, 4 discs): 15 of 15 placed, dropped 7 trees, 21 shrubs, 12 grass strips and tufts, 4 props (a disc of 400 m over the
road: the 4 generated, none of the edits' own); renders show the log stack's cut ends to the road and the lamp post's arm over it.

### Edits version 2, `locate`, `segment.sh` (2026-11-27)

Format (`rbr_stage_edits` crate docs have every field): version 2 adds `building_edits`, `building_adds`, `tree_edits`, `tree_adds`, `hedges`, `patches`; a version 1 file
reads as a 2 (new sections empty), `save` writes 2, an empty file writes none of the sections. Generated objects are addressed by position, not id: class and `(e, n)`, the
nearest within `radius` (building 4 m, a point inside a footprint first; tree or shrub 1.5 m, `class` tree or shrub), or a building by OSM way `osm`; no match prints
`edits: ... matched nothing`. Order: generated, removals (discs, entries, shrubs under hedges), overrides, additions. Buildings: `edits::apply_buildings` at the footprints (after
the LiDAR-only ones are added, before `buildings::make`): `to`, `yaw` (compass heading of the `w` side), `size [w, d]` (the footprint becomes that rectangle), `remove`; the look
goes through `Context.styles` by footprint id (`eave` or `storeys` x 2.8 m over the highest ground at the walls, `pitch` degrees with the ridge kept along the long side, `roof`
slate/terracotta/fibre_cement/metal, `walls` stone/render/brick/cladding, `colour` `#rrggbb` for render and cladding; colours go to palette swatches after the shed ones,
`Set.extra`, `palette_with`); an added building is a footprint with id -1,000,000 - k and defaults 10 x 8 m, 2 storeys, slate, 35 degrees, stone; colliders by the 30 m rule, a
warning if one is dropped near the road. Trees: `edits::apply_trees` on the placements in `cli.rs` after the discs and before `treeset` (kind, `species` kept as text and not
drawn, `height`, `crown`, `to`, `remove`; adds take kind defaults, ground from the stage's ground); a hedge drops shrubs within `width` of its line and stands `TreePlacement`
shrubs every 1.2 m (0.9 trimmed) of `height` and crown `width / 2` (`trimmed` only makes them denser and even: treeset's trimming stays its own, near buildings); a patch drops verge
grass and shrubs inside (its ground kind is text). `tm-build.json` `edits.v2` has counts and warnings; build line `edits v2: ...`. Without `--edits` a piece build 1.2-1.8 km is
byte-identical to staging (`diff -r`); with an empty version 2 file only `tm-build.json`'s `edits` key differs.
`rbr-track-maker locate --stage DIR --lidar DIR (--s M | --d M | --t SEC --alignment FILE) (--pixel X,Y | --map E,N[,Z])`: the camera on the driveline at that distance, 1.3 m up (the
compare sheets use 1.2: `--height`), pitch 16.5 up, horizontal FOV 100, 1280x720, `--yaw` offset (alignment.json has none); the ray marches a 0.5 m grid of the highest LiDAR
return (not power lines), hit e, n, z, distance; no LiDAR: the road plane. `--map` gives the pixel. Linear lens: the frames have barrel distortion (edges), grazing rays
(pixels near the horizon) give no range. Landmarks (pole bases and building corners in frames, pixel by eye, error to the LiDAR pole or OSM vertex): s 2500 pole 0.5 m at the
alignment's s; s 6900 two house corners 2.0 and 0.9 m; s 4150 H-pole 3.7 m only at s - 15 m (15.8 m at 0); s 12700 shed corner 1.7 m only at s + 10 m: the alignment is 10-15 m
off at those spots, the lens and ray cast about 1-2 m.
`scripts/track-maker/segment.sh FROM_KM TO_KM [EDITS] [--label L --step M --at "M..."]`: piece build into TM_seg (full flag set), shifted alignment copy (route - (from x 1000 - 60)),
`video-compare.py` sheets at every 50 m into `spa-chevron/segments/<from>-<to>[-label]/rNNNNN.png` (named by route metres; the labels on the sheets show the piece's driveline
s), prints the edits and warning lines. 0.6 km: build 30 s, 14 sheets 10 s. Edits live in `rerbr-tracks`, never in git.

### Authoring 2: one distance, labels, new edit kinds, several edits files (2026-11-27)

- One distance = the driveline's `s` of the full stage (`driveline.ini`, index x 2.5). The route polyline's metres (`--route`, the file's line cleaned and smoothed every metre) fall short of it:
  21 m at s 6800, 30 m at 13400 (the fitted line wanders; `where --route-m`). The full build does NOT read the hand lists (`--fences`, `--guardrails`, `--gutters`, `--props` `s`/`from`/`to`,
  `--road-look`) in route metres: it reads them as the arc of the fitted line from the start of its cut (`line.at + Course.from`), which is s + 10 for Chevron's `--from 0.06` (the cut starts at 0,
  the start line is 60 m on, the driveline begins 50 m before it, at arc 10; `authoring::list_offset` derives it from tm-build.json's `source`). `where` prints it as `hand lists` / `list_m`.
  The full build is unchanged byte for byte (`diff -r` of a full 0.06-13.55 build against a build at the branch point, fresh cache copies, every hand list given; piece 1.2-1.8 too).
- A piece build read the same lists as arc from the cut's start (an old fence run at 175-325 showed in every piece; gutters and the road look took raw route metres, so no two lists agreed).
  `build --full-stage DIR` (segment.sh passes TM_chevron) projects the piece's first fitted point on the full stage's driveline (`s_lo`) and reads all lists as the full build does (rails, fences,
  props shifted by `s_lo + list_offset`; the gutters' and road look's origin likewise); `tm-build.json` gets `s_offset`, the full s of the piece's s 0. A piece's fit differs a little from the
  full fit, so an item stands on the piece's own line (decimetres at 6.5-7.4 km), not on the full build's exact points. Without the flag a piece reads them as before.
- `rbr-track-maker where --stage DIR [--route F] (--s M | --route-m M) [--lateral L] [--json]`: map e, n, z (driveline), heading, route metre; L is + right; a piece stage takes the full s (its
  `s_offset` is added). `where --alignment IN --out OUT --shift M` rewrites alignment.json (video second to route metres) as full s minus the shift (segment.sh: the piece's `s_offset`).
- segment.sh: sheets named by the full s; beside each `rNNNNN.json` (camera eye, axes, lens, s, route metre, projected shapes) and `rNNNNN-labels.png` (the render with the generated buildings'
  footprints at foot and roof, `osm N` / `lidar N` / `added N`, the edits' entries as `list[index]` by kind colour, the generated trees within 60 m as dots tagged kind letter and height; a shape
  the LiDAR surface lies over on the ray is dimmed, there is no render depth); `objects.json` (`build --objects FILE`: buildings with ids, rings and drawn heights, trees as placed).
  `--name STAGE` for parallel workers, several edits files or a folder, `--no-lidar` (labels take 4-10 s a sheet, mostly the LiDAR read). `rbr-track-maker labels` writes the JSON
  (`labels::project`; test: a known point lands on its pixel), `scripts/track-maker/label-sheet.py` draws it. `locate --what --objects FILE` names the building whose footprint prism
  (footprint, drawn height) the pixel's ray enters (pixels above the horizon have no ground hit), else the building and tree nearest the hit.
- Edits v2 additions (version stays 2; old files read): `fences` `{line, type wood_post_wire|concrete_post_wire|mesh|picket, height 1.2}` by `barriers::pasture_with` (posts every 3.5 m, wires
  scaled to the height, mesh a wire every 12 cm, picket slats every 14 cm and two rails; no post within 0.3 m of the strip or 6 m of a side road stub; posts within 15 m of the driveline collide
  on the ground id, wires and slats never); `walls` `{line, type drystone|mortared_stone|concrete|rendered, height 1.2, thickness 0.4}` by `barriers::build` as an OSM wall (`Way.half`; piers, end
  pillars and coping as OSM walls; 0.3 m off the strip; collision within 15 m); the stone types take the stone photo, concrete and rendered flat colours; `patches` ground
  `gravel|dirt|lawn|pasture`: a cover of 0.5 m cells 3 cm over the ground (flat colour, drawn only, none on the strip) and, for gravel (id 17) and dirt (133) only, the yards' surface id on the
  ground and road-band triangles under it within 40 m of the road (the `--yards` loop; a patch overrides a yard). Physics: a gravel or dirt patch is a loose surface under the tyres, nothing else changes;
  lawn and pasture keep the ground's id and drop grass strips and shrubs as before.
- Several files: `--edits` repeats or names a folder of `*.json`; merged in file-name order (`Edits::load_many`), entries side by side, a warning per pair of entries two files both address
  (a building by OSM way or within 4 m, a tree within 1.5 m, props and adds within 0.3 m, lines and polygons with the same ends); applied in the order written, so the last file wins a field.
- Demo 6.5-7.4 km (`segments/6.5-7.4-demo-a|b`: the pilot's file plus a mesh fence at 6820-6860 left, a 15 m concrete wall at 7150 left, a gravel yard at 6990 right, and a second file with one
  building edit that the pilot's file also had: the merge warns). Whole stage with those edits (full 0.06-13.55 build, `prepare`, `probe`, headless autopilot `--car 2 --top-speed 25`): fullest
  cell 56 826 (as staging), creases p99 1.14/1.10 deg, steps over 2 mm 1/km, no surface 0 %, autopilot finish 901.31 s (staging 901.31), widest off 3.3 m. The wall at 7150 stands behind the
  pilot's hedge there (only its label shows); 587 ground triangles take the gravel id. Unverified: the look in the game, a piece's items against the full build's points to the decimetre.
- Viewer edit mode loads, saves, marks (polylines), selects, moves, copies, deletes and undoes `fences` and `walls` (`Item::Fence`, `Item::Wall`); no field UI.

### Ground cover (`covers` edits, `cover.rs`, 2026-11-27)

Format: `{"polygon": [[e, n], ...], "kind": "bracken" | "bramble" | "scrub", "density"?: 0..1 (1), "height"?: [lo, hi]}` in `covers`. Behaviour: after the other edits (`cli.rs`), `cover::seed`
puts shrub cards on a jittered grid inside the polygon (understorey's hash; step 1.4 / 1.6 / 1.9 m, heights 0.5-0.95 / 0.7-1.3 / 1.0-2.0 m), `TreePlacement.cover` carries the kind;
`treeset` draws them at their own height (no growth, no hedge swing): bracken in the bracken-brown atlas (`GRADE_BRACKEN`), bramble in the bare/brown shag atlases, scrub in the olive/yellow ones.
They go through `clearing::clear` like every shrub (1.5 m from the line, cards 1 m off the paved edge). Cards only, 8 triangles each, no collision. Without `covers` the build is unchanged
(piece 1.2-1.8 km, `diff -r` against the staging binary: identical). Cost: 8.2 triangles a shrub (piece 7.9-8.2: 690 shrubs, +5638 drawn). Chevron's `bake/edits/cover.json` (local): 16 entries,
about 4 080 shrubs, about 33 k triangles (whole stage was 2.94 M). Evidence: survey of the whole stage at 100 m (video above, render below), an entry only where the video shows bracken, bramble or scrub
on a bank or verge and the render is bare earth or grass (banks 8000-8260, 8370-8560, 8570-8760, 9570-9740, 11170-11340, 12170-12260 left; verge bands 2760-2960, 4380-4560, 6040-6140);
before/after sheets `segments/cover-compare/`. Seen: the bare bank at 8000-8100 right and the 12200 left cut are carpeted; on steep banks the cards read as rows. Not done: viewer edit tool (the
viewer ignores `covers`), colour per kind from the video (bracken is brown, the video's ferns are green-grey), 13000 left (the video is 40 m ahead there, no effect seen), pasture verge entries
at 440-540 (dropped, rank grass not scrub). Alignment is +-30 m, so polygons follow the LiDAR bank, not the frame.

### Tree cards at 512 texels with crown relief (2026-11-27)

- Opt-in (`trees::CardStyle`, `prototype_styled`; the shared default stays VIEW 256, no relief, so the Assetto converter is unchanged; `model_range` follows the atlas's view): `treeset::CARD_STYLE` is view 512 (views rendered at 1024, `SUPERSAMPLE` 2); the atlas of a tree is 2048x512. The bake key carries `VIEW`, so old bakes are not reused (`BAKE_VERSION` 3, `SHRUB_VERSION` 8); the card range (`card_range`) halves, so near models now end at 40 m for most trees (was up to 73 m for big ones): fewer model triangles, cards as fine as before at their range.
- `trees::relief` shades each baked view from its depth: a texel behind the foliage around it (box mean of depth at n/40 and n/128 texels) is darker, rims and protruding clusters lighter; the shading is normalised so the view's mean colour is unchanged (the November grade does not move). Used by the tree cards, the hedge side card and the shrub views.
- Piece 11.0-11.6: Textures.zip 87 -> 121 MB, build 29 -> 73 s (warm cache), tree cache dir 55 -> 57 MB; no OOM under an 8 GB cap. Sheets `segments/{7.4-8.0,1.8-2.4,11.0-11.6}-veg-{base,a}`.
- Not done: near models closer/denser (the 40 m minimum is `TREE_MODEL_RANGE`; 4.1 k triangles each, the stage was at 2.96M of ~3.1M); distant conifer cards' streaks: fixed below (tall views).

### Tall views for conifers (2026-11-27)

- Cause of the vertical streaks: a card's view was square (512 texels) but a spruce card is 7 m wide and 19 m tall, so the tree was squeezed 2.7x vertically into the texture (27 texels a metre up, 72 across): the whorls' tiers (~0.6 m) were under-resolved and magnified vertically into streaks. The bake itself (alpha, relief) was clean; looked at the atlas PNG and at crops.
- `trees::CardStyle::tall` (opt-in; the shared default and the Assetto converter keep square views): a view is `tall` texels high and as wide as the card's shape asks (at most `view`, multiple of 8, never making the atlas read as 1 or 2 square cards). `treeset::CARD_STYLE` has `tall: 768`: fir 288x768, pine ~336x768 a view, ~40 texels a metre both ways. `relief` scales follow the view width (`relief_rect`), `model_range` the view width, `crown_fill` the four views' width. `BAKE_VERSION` 4.
- Textures.zip of piece 7.4-8.0: 117.0 -> 106.1 MB (the conifer atlases are 1152x768 against 2048x512). Sheets `segments/{7.4-8.0,4.0-5.0}-{base1,tall1}`, `7.4-8.0-tall2`.
- Not done: variation of height/tilt within stands (heights come from the LiDAR, width jitters already; `Placed` has no tilt).

### Lighting: our renderer, not the video's exposure (2026-11-27)

The foliage and near-ground colours were matched to the video, whose camera exposes for the sky: under our lighting the woods
read near black. The reference is now AC Crequy 2025 (northern France, same feel as the Ardennes), rendered by
`video-compare.py` under `--clouds heavy`: foliage value 0.34, saturation 0.26; ground value 0.32. Before, TM_chevron gave
foliage 0.16 / 0.50 and ground 0.23. `treeset::lit` multiplies every card grade and tint by `LIGHT` 2.6 and their colour
(offset from the mean) by `LEAF_SAT` 0.45, so the video-tuned hues stay. `SHADE` (trees in closed stands) went from 0.5 to 0.7.
The ortho near curve went from `DARK_GREEN` (8, 0.27) to (8, 0.46) and from `DARK_OTHER` (4, 0.10) to (6, 0.17), floor 18.
The verge tufts' `GAIN` went from 0.25 to 0.3. Pieces 7.4-8.0 and 1.8-2.4 (`segments/*-light2`): foliage value 0.25,
saturation 0.47; ground 0.26-0.29. The auto-exposure takes back part of any gain: LIGHT 2 to 2.6 moved foliage value only
0.23 to 0.25. The rest of the saturation gap is in the baked textures, not the gains.

### Village houses under our lighting (`buildings`, 2026-11-27)

Houses against Crequy's (AC_crequy_2025, `--clouds heavy`, `video-compare.py` on the converted stage): render luma of Crequy's walls and roofs 47-76, ours (stone 70-75 at `STONE_GAIN` 0.48, slate 90) were already level, so the gains moved little: `STONE_GAIN` 0.6, `RENDER_GAIN` 0.9; slate went from blue-violet to neutral (tint row 1 [1, 1, 0.97], was [0.94, 0.98, 1.08]), window glass [44, 44, 42] (was blue). Two walls' olive/green render colours (20, 23) greyed. Windows gain two glazing bars (a cross, frame colour) and a pale lintel, doors a lintel: +2 804 triangles in piece 6.5-7.3 km (6 973 to 9 777, 57 buildings; about +50 per house, roughly +15 k over the stage's 40 k, not measured on the full build). The stone, brick, slate and corrugated photos were already the layers' textures. Per-building material and colour is already in edits v2 (`walls`, `roof`, `colour`). Sheets `segments/6.5-7.3-{before,after,after2}`. Not done: per-building edits for the video's houses, textured barn cladding (sheds' walls are flat swatches on the corrugated layer), shutters, porches.
- Villages against the onboard video (2026-11-27, `buildings`, pieces 6.5-7.3 and 12.2-13.5, sheets `segments/{6.5-7.3,12.2-13.5}-{before,after,after2}`): at s 7000 the farmhouse read as pink brick from the red `SWATCH_SURROUND` round every window and its warm brown wall colours (the stone photo is luma only, the swatch gives the hue). Now: surrounds are pale stone (`[140 134 124]` x `STONE_GAIN`), no red except the one brick wall colour (15, 1 house in 24); six warm wall colours greyed toward the schist's grey-brown; frames white 50 % / dark grey 30 % / dark brown 20 % by id hash (`SWATCH_FRAME_GREY`, `_BROWN`), house doors dark brown. Sheds: muted green (10 %, was a vivid 25 %: the s 6950 barn was a green wall), grey 35, brown 8, cream 12, dark grey 25, grey-green 10; fibre-cement roofs one column darker (`CEMENT_COLUMN` 0, the s 12550 barn's roof was pale against the video's dark one). The 12.45 km barn is in OSM and drawn at its size; it was only too pale. Triangles unchanged (13 882 in 6.5-7.3, 17 397 in 12.2-13.5). Not done: timber-clad sections, per-house wall photo variety beyond the palette, hand edits.

Road colour against the video (sweep of 2026-11-27, 27 frames, road box below the horizon): video RGB median 79/70/57
(R/G 1.10, B/G 0.83), render 104/93/80 (R/G 1.10, B/G 0.87). The road look's warm tint is right; the render is 1.3x
brighter, which is our renderer's exposure, not a colour to fix. The verge's orange share (28 % against 4 %) comes from the
shrubs and hedges, not the road or the grass.

- Damp November road detail (2026-11-28, `look::{mouths,damp,surface,finish}`, `road::{Tune,dirt_texture,damp_texture,normal_texture}`;
  branch track-maker/road-detail): the video's lanes are uniform fine mid-dark tarmac with dirt washed in at the side-road
  and track mouths, damp blotches under the canopy and in hollows, darker wheel tracks there, and sparse leaves kept to the
  edges; ours had uniform 0.24-dark wheel bands, leaves scattered over the full width at litter 0.9, and clean tarmac at every
  mouth. Now, all behind new optional road-look fields (absent: piece 1.2-1.8 km `diff -r` identical): `mouths` (0..1) lays a
  baked dirt fan per side-road/track mouth found from the geometry (11 m, mud or gravel by the track's kind, wheel-carried
  streaks, under the paint); `damp` ranges lay translucent dark blotches weighted to the wheel tracks (drawn only, under the
  paint); `surface` scales the tracks (0.5), the leaves (0.35) and adds fine aggregate grain (0.6) in the diffuse; `finish.normal`
  puts a procedural normal map on the road variants (the road path already reads it: `ReRbrEffect=BTB_DiffuseBump` at the
  diffuse's UV, no shader change). Chevron's `bake/road-look.json` (old copy `bake/road-look.pre-detail.json`) takes mouths 0.8,
  damp 2400-2900/7400-8800/9600-10400 and surface 0.5/0.35/0.6 with normal 1.0. Sheets `segments/{2.4-3.0,7.4-8.8,9.8-11.0,12.2-13.2}-road-{before,after}`
  (10+ spots incl. the 2637/8808/12700 mouths, woods, villages) with road-box crops: dirt reads at the mouths (2640 right,
  12700 left gravel), tracks softer everywhere and darker in the damp, leaves sparse. Road-box median luma hardly moves
  (the per-250 m gains are stale after the lighting change, out of scope). Cost: one DXT1 normal map (1.4 MB) and ~40 small
  dirt/damp textures (~1.2 MB a stage). Two traps found: overlays took the gain step key for the gain (5x light, use
  `Look::values`), and fully-clear texels tip a translucent material into alpha-tested cutout (`scene::alpha`: partials must
  outnumber clears), whose dark texels render opaque black: dirt and damp carry an alpha floor (tested). Not done: the
  `ReRbrSheen` dry sheen is parsed and written but the renderer only shades it on opaque draws (`stage/btb.rs`: the ribbon's
  alpha edge keeps it translucent), so damp stays diffuse-only; a per-pixel wetness or a sheen on the ribbon needs renderer
  work (or an opaque ribbon with a geometric edge). No 1024-wide diffuse (same conductance: procedural grain at 512 instead).

Buildings near the road are checked against the paved edge (`cli::paved_half`, the LiDAR strip's half width plus its
offset, as `clearing` uses), not the line's nominal width (up to 9 m in villages, where yards and gravel aprons count): on
6.5-7.3 the nominal width dropped 6 houses, among them both stone houses at s 7000 on the left and one with a hand edit;
the paved edge drops 1. A hand-styled building is never dropped. The build log lists each dropped id.

## Pipeline

fetch, route, profile (fit to raw ground points, not the gridded model), `remesh::build`, cover, trees and
buildings, write (writer's meshes, textures, collision, `driveline_ini`, `pacenotes::notes_with`, `spawn_ini`,
`write_provenance`), check.

## First milestone: one Chevron kilometre

Exit: driveline within about 0.5 m of the real road centre; no vertical-acceleration spikes on smooth tarmac;
a crest, a junction and a fast kink feel right against onboard footage. Checks: `stage-sweep.sh` autopilot, collision
holes, vertical acceleration along the line, driveline against the ortho road, pacenote sanity, frame time, fixed
viewpoint shots (`preview::viewpoints`).

## Reference video

- The organiser's onboard drive-through (720p, 1070 s) is kept locally with an alignment of video time to route
  distance (`scripts/video-frames.py` extracts frames by distance). `scripts/video-align.py` makes it: the camera's yaw
  (phase correlation of the central horizon window; FOV about 100 deg) is matched to the driveline's heading by a
  Viterbi over time and distance, with the 26 landmark anchors as soft constraints. Route distance and driveline s
  agree to 1-2 m at the start and drift to about 37 m by 12.9 km (route 0 = driveline 0; stage d = s - 50). Evidence:
  heading residual 6-11 deg rms over 20-900 s against 19-59 deg for the landmark map; leave-one-out on the
  original anchors median 25 m, max 39 m (one anchor, 4578, is probably wrong by 270 m); variants move it at most 10-50 m
  from 1 km on. About +-30 m from 2 to 12 km, +-60-90 m in 0-2 km and the last km. The car stands at the line until
  about 25 s. Overlay icons (ANTI-CUT at 1.4, 3.0, 3.5, 4.8, 7.5 and 7.8 km) are in its `markings.json`. Nothing from the
  video is committed.

- Alignment v3 (2026-11-27, branch track-maker/video-align-3): `scripts/video-align.py` got `--hand FILE` (hand-confirmed landmarks: video
  second, driveline s, sigma, soft anchors), `--holdout FILE` (landmarks kept out, error printed), `--bias M` (anchors fitted at s + M, path
  written minus M: every landmark read the free path 0-20 m ahead, median 13, a start offset the Viterbi carries), `--where BIN STAGE` (route
  metres written as `rbr-track-maker where` has them) and the tube default 800/800 (v2's). Found: v2's route metres were the polyline's arc,
  `where` (segment.sh, `where --alignment`) is up to 15 m longer by 13 km, so sheets showed the camera that far ahead; `video-compare.py`
  plain mode and `locate --t` read the map value as driveline s, which the route falls 45 m short of at 13.3 km (use `alignment-dl.json`, the
  map converted by `where --alignment`). 7 landmarks fitted (notes' pole/corner checks at 2500, 4150, 6900, 12700, plus 1692, 5586, 13191
  read from render strips), 3 held out (280, 4992, 13432): held-out error +7, -5, +5 m against v2's +20, +9, +32 (landmarks read to +-5-8 m by
  eye; the bias was chosen after seeing them). Not solved: 0-2 km, the forests (no landmark readable), so +-30 m there. Dropped: ground flow
  (windscreen marks), skyline vs LiDAR horizon (a `dsm` dump was tried and reverted), PICC pole columns (pole-spacing ambiguity), forest
  strips by eye. Numbers and the rebuild command: `reference/README.md` (local).

### Video against the build (`scripts/video-compare.py`)

- `bash -c 'source scripts/dev-env.sh; python3 -I scripts/video-compare.py TM_chevron REFERENCE/alignment.json'` renders
  the stage with the viewer's fixed `--camera` (x, up, north = driveline x, z, y; stage name `<folder>/track-1_M`) at each
  distance (route distance taken as driveline s) and stacks it under the video frame (rows 0-647: the banner starts at
  648); 55 sheets of Chevron take 40 s. Eye 1.2 m over the driveline (assumed in-car height; the video gives no
  separate height: the road looks about 1.8 times wider in the render at the same row, which is width and height
  together), heading and slope of the driveline plus 16.5 deg up (the video's horizon sits at y 520-555 of 720 on
  flat road), horizontal FOV 100 deg (video-align.py). `--search M` renders offsets and picks by correlation of blurred
  gradient magnitude: unreliable (peaks 0.1-0.25, flat, shifts with the metric, a skyline-profile metric chose other
  offsets) because the real trees and hedges are not ours; use plain mode and read offsets by eye (bends, poles).
- Differences, Chevron 2024 video against the build (all stretches): (1) the road is wider and lighter in the render
  at every distance (video: 3 to 3.5 m of worn grey, verges and mud edges; build 4.5 m, uniform); (2) hedges and
  roadside rows are missing in the open stretches (0.25-0.75, 3.75-5.0, 5.5-7.0, 12.0-13.5 km: hedges, fences,
  stone walls at 0.25 km, a verge strip), so the road runs through bare green fields with sparse single trees;
  (3) wooded stretches (1.5-2.0, 7.5-11.75 km): the render's tall, thin, bright-green flat-coloured crowns with bare
  trunks and no understory against dark dense forest with undergrowth, conifer blocks and leaf litter (video
  canopy is autumn yellow, brown, dark green); (4) cut banks and slopes are smooth steep mounds with a blue-green
  cast and a frost-like sheen (1.5-2.5, 8.0-9.0, 9.75-11.5 km), the video's are rough, brown or wooded, banks that rise
  from the road edge; (5) sky and light: blue sky with a sun disc (12.5-13.5 km) against overcast grey with no
  shadows, so the whole render is brighter and colder; (6) no power lines, poles, houses, fences, signs or
  guard rails (poles on 0.9, 2.25, 4.5-6.5, 12.75-13.25 km; houses at 4.0, 7.0, 12.75 km; barrier at 8.5 km);
  (7) the field colour fades to pale beige or white in the distance (1.25-1.75, 5.5-6.25, 13.5 km) where the video's
  pasture is saturated green; (8) bends, grade and the horizon's hills agree well where checked (1.0, 3.0, 7.0,
  8.25, 9.0, 12.0 km).
- Sky and weather (2026-11-26): the viewer's `--clouds`, `--sky` and the physical sky act only under `--enhance all` (lighting);
  without it `--clouds heavy` changes nothing visible (`scene.rs` sets the cloud cover, but `video-compare.py` renders passed no
  `--enhance`, hence the flat blue frames: `--viewer-arg=--enhance --viewer-arg=all` is needed). A BTB stage has no weather of its
  own: its weather rows are map 41's, picked by `track.ini` `weather_good`/`weather_bad` (`notes/btb.md`), else `41M_crisp_clear`.
  The build writes `weather_good=41O_M_norain_lightcloud` (grey, darker, cool; broken cloud, blue holes). Closest to the video is
  the launcher's Custom Overcast (`--clouds heavy`, no rain, no fog; mean sky 175-189 against the video's 166-178, no blue); no
  dry heavycloud row exists (`lightfog_heavycloud` is a 1 km white-out), so a stage default of full overcast needs a
  `[ReRbrAir]` clouds key in rbr-btb and the renderer. `[ReRbrAir]` `mist` has no effect under overcast; `exposure` moves little.
  Renders: `~/rerbr-tracks/spa-chevron/bake/shots-sky/`.

## Props library (research, 2026-11-27; nothing integrated)

Local only, never committed: `~/rerbr-tracks/assets/CATALOGUE.md` (wanted list, vanilla inventory, 90+ assets with licence, path, triangles, loadability, previews, gaps).

- Found: 30 Poly Haven CC0 models (benches, lamp, bins, barriers, stumps, rocks, crates; photoscans of 0.6-100 k triangles, so a Blender-decimated `lo/` copy at 3 k each), 42 Kenney CC0 low-poly GLBs (log stacks, fences, cones, farm tractor, cars), OpenGameArt CC0 (hay bale, cows, sheep, cars, lamp/bench/bin set, mailbox), and Wikimedia's 137 official Belgian traffic signs (SVG, tagged public domain; 12 fetched, the rest rate-limited with HTTP 429). Roughly 0.2 GB. Sketchfab and BlenderKit need accounts: skipped.
- Vanilla RBR (read from the player's `Maps/`, 58 stages): `.trk` placements are collision boxes only; the reusable visual props are the 82 named `(1,6)` interactive objects of `.lbs` (cones, `RS_*` stage boards, rally triangles, banners, wood and "pig" fences, logs, picnic table, signs; 12-136 triangles) which `lbs::Chunk::Interactive` reads. Trees, rocks and buildings are baked per block in `(1,0)` and the `(1,1)` lanes with no model identity, so they cannot be placed. Open: the `(1,6)` texture keys are not stage texture indices, and UV offsets by vertex size are undecoded.
- `gltf.rs` today loads only a single node's primitives from `.gltf` + external `.bin` with JPEG colour maps, ignoring node transforms and vertex colours. Poly Haven single-node models (bench, tyre, stumps, trunks, barrels, barrier, crate) load as is. Not loadable yet: GLB (all Kenney), multi-node scenes (node transforms), `baseColorFactor`-only and vertex-colour materials (OGA cars, cows), embedded or PNG-only textures. Not run against these files; read from their JSON.
- Gaps (stay procedural or are modelled): utility poles with cross-arms and transformers (the commonest Chevron object), W-beam guard rails, wire fences and field gates, rally chevrons, tape, gantry and spectator furniture, village boards with text, wrapped silage bales, wayside crucifixes.

Integration plan (not started):
1. Loader: extend `gltf.rs` with node transforms (TRS and matrix, flattened per primitive), GLB (JSON + BIN chunk, embedded images), `baseColorFactor` and `COLOR_0`, PNG colour maps. A `propmodel` module bakes a model once to the writer's triangles (cached like `treemodel`, keyed by file size, time and constants): metres, Y up, origin at the foot, a named `PropModel { tris, footprint, collider }`.
2. Drawing and collision in `props.rs`: a `Kind::Model { id }` arm in the drawing match places the baked triangles with the existing stepping-out and yaw logic (`out_of_road`, `lift`), a box or cylinder collider from the model's footprint inside the 15 m collision range (never the render mesh), and the same LOD and triangle budget rules (`<= 3 k` triangles, 6-8 m cull for small items). Existing procedural arms stay as fallbacks when `--prop-models DIR` is absent, as with `--tree-models`.
3. `rbr-stage-edits`: today's `Kind` (`sign`, `chevron`, `marker`, `lamp`, `logs`, `bales`, `bench`, `bollard`, `post_box`, `waste_basket`) maps onto the library by id; add `Model { id: String, scale: f32 }` (ids = the catalogue slugs, validated against a `props-library.json` index in `--prop-models`) rather than one variant per object, plus a sign `code` (`"A1a"`, `"C43_70"`) selecting the Belgian SVG texture. The viewer's edit mode lists the index. Rocks, stumps, trunks, barrels, tyres and vehicles come in this way.
4. Signs: rasterise the Wikimedia SVGs once (`rsvg-convert`, 256-512 px) into the plate texture of the existing procedural plate geometry, which keeps the physical shape and gets a real face.
5. Licences and credits: the library folder holds one `SOURCE.json` per asset (asset, url, licence, authors, date). The build writes the used assets with licence and authors to `tm-build.json` and the stage's comment next to the existing Poly Haven, SPW and OSM credits. CC0 needs no credit but is listed anyway; any CC-BY asset must carry its attribution there; only CC0 and public domain were taken so far. Nothing from the library is committed: models stay in `rerbr-tracks/assets`, like the trees.
6. Vanilla objects (needs a decision against "no game assets", see Open): a build-time reader of the player's install following the same trust model as original textures; the work is a draw-to-triangle converter for `Interactive` objects and the texture-key map. Until decided, use the CC0 library only.
7. Order: (a) `gltf.rs` transforms plus GLB; (b) `propmodel` and `Kind::Model` with bench, tyre, barrel and stump as the first four; (c) sign textures from the SVGs; (d) the edit-mode list and index file; (e) trunks, rocks and log stacks; (f) vehicles and cattle, which need ground-following and vertex colours; (g) model the gaps (poles first). Verify each step with a shot against the video and the usual triangle and collision counts.

- Props library, loader and index (2026-11-27, `gltf.rs`, `propmodel.rs`, `propindex.rs`; branch track-maker/prop-models). `gltf::Gltf::scene` flattens the default scene (TRS and matrix, hierarchy; skinned meshes in bind pose), reads GLB, embedded and PNG colour maps, `baseColorFactor`, `COLOR_0`, 8/16/32-bit and normalised accessors, percent-encoded URIs; `primitives(name)` (trees) is unchanged: a piece build (km 1.2-1.8, fresh tree cache) is byte-identical in every file, 44 cache files too, against the commit before. Not read: data URIs, sparse accessors, non-triangle modes, animation.
  Frame (`propmodel`): glTF +Y up, front +Z, right -X; prop frame x right, y forward, z up, bbox centre at 0, lowest point at 0; `Model.size` = [x extent, forward extent, height] after `unit`. `yaw` = compass degrees clockwise from north of the front: 0 front north, right east; 90 front east, right south. Feet at the mean ground under the box less 5 cm. Colour-only materials and vertex colours (unused by Poly Haven) become a per-model palette texture (4x4 texel cell per colour, unshared triangles); colour maps are capped at 1k and DXT-encoded. Collider: the box (size x scale), 10 triangles, only for `collides` models within 15 m of the driveline with all four corners off the paved strip. API: `Models::open(index)`, `propmodel::draw(&Models, &[Placed{id,e,n,yaw,scale}], &Context{ground,clear,reach,wall}) -> Drawn{pieces,collision,credits,skipped,placed}`, `propmodel::write(&pieces, origin, objects, bank, sections, names)`; credits go to `tm-build.json` `prop_credits`. `build --edits FILE` draws the edits' `model` props through it (`edits::models`); the index is `--props-index FILE`, else `$RBR_PROPS_INDEX`, else `<--tree-models>/../props-index.json`, read only when the edits hold a model.
  `rbr-track-maker props-index --assets DIR --out DIR/props-index.json`: ids `<source>/<asset>[/<sub>]` `lo/` copies preferred, CC0 and CC-BY only, trees, shrubs and kits skipped with the reason. A source allowlist (`SOURCES` in `propindex.rs`: `polyhaven`) takes photoscans only: Kenney and OpenGameArt (cartoon cows, cars, bale, cones, fences) are skipped with a printed reason, by decision; vehicles and animals stay empty until photoscanned sources exist. Units are 1 (Poly Haven is in metres). The loader, palette and vertex-colour paths stay for later sources. Poly Haven `boulder_01` lo is still 26 k triangles. Index: 28 Poly Haven models (farm 7, furniture 8, nature 11, roadworks 2).

## Open

- Road roughness: LiDAR does not resolve bumps under about 0.5 m, so the spectrum is a tuned parameter.
- Assets: no game or community assets may be used; trees are CC0 Poly Haven models kept outside git; buildings and decks tile CC0 photos as layers over a palette colour.
- Ground colour: flat green; the 2023 orthophoto (25 cm) or a classification of it should colour the ground and the
  vista. Trees and buildings: canopy height needs SPW's point cloud or MNH (custom download only).
- Bridges: a texture on the slab and parapets (stone, green railing), water under them, an arch's shape; smaller
  bridges and culverts (under 2 m) are driven as dips.
- Width over 7 m where the bench is wider than the road (junctions, hairpin apexes, verges as flat as the road):
  check against the orthophoto.
- OSM is ODbL: credit it; share-alike applies only if derived data is distributed.
- Haze keys under `--clouds heavy` (2026-11-27): `aerosol`, `fog_color` and `sky_tint` have no effect there (`skylight::sky_uniform` takes them only on clear days; overcast uses `GREY_AIR`; renders identical at `aerosol=0.2 fog_color=0.3,0.4,0.45`, `sky_tint=0.5`); only `exposure`/`saturation`/`grade` act, globally (`exposure=0.85 saturation=1.3`: far 105/111/106 to 96/104/98, road 48/43/37 to 45/40/32). Darker far hills need a renderer change (a stage haze override on overcast), so `SETTINGS_INI` stays.
- November grass (2026-11-27, km 1.25, `--clouds heavy`): the photo's green passed the grade untouched (render 94/116/89 against the video's 44/57/30). `ortho::grade` now takes green pixels to `GRASS` 0.84/1.09/0.57 of their luminance x0.6: render 83/98/69. Albedo -40 % moved the output only about 15 %, a fit of out = 0.36 x albedo + 69: the overcast `GREY_AIR` in-scatter dominates even at 30-80 m, so the near ground too needs the renderer's overcast haze lowered; the build cannot reach the video's darkness.
- Verge paint (2026-11-27, `verge.rs`): the pale band beside the road (compare-4, e.g. 6.0 km right) was the photo's sunlit shoulder and the road's own grey showing through the road texture's alpha edge. The near ring's photos now go towards damp mud-grass (`MUD` 0.98/1.0/0.66 x luma held to 38-70, x0.8) from 0.4 m inside each paved edge (the ribbon's, shift included) fading out to 1.2 m outside; with `--road-texture` only. Test piece km 5.4-6.6: no pale band left.
- Gutters (2026-11-27, `gutters.rs`, `--gutters FILE.json` of `gutters`: `from`, `to` route m, `side` left|right, `width`; drawn only with the flag): in villages and by the cemetery the video's road has a concrete "filet d'eau" along an edge, 0.25-0.5 m, lighter than the asphalt (about x1.3: 82/77/66 against 63/58/47 at 250 m right). Survey of frames50 (local `bake/gutters-chevron.json`, 880 side-metres in 9 runs): left 30-125, 225-335; right 225-335 (0.5 m, widest), 1330-1440, 12630-12830, 13225-13275, 13325-13400; both 3870-3935 (faint, unsure). Nothing clear at 6.6-7.1 km (gravel yards and hedges meet the asphalt) or in the rest of 3.8-4.2 km. A thin ribbon (`build`) from the paved edge outwards, three columns, 0.5 m sections, narrowing to nothing over 4 m at each end; heights are the paved edge's (the verge falls 4 cm there, so the strip stays flat and meets the ground where that is higher). Drawn 3 cm over the surface in a flat concrete material (the road's colour's luma x1.2, one material per light gain of the road look, split in 10 m pieces); collision on the road surface id, its edges on the surface and the middle column 1 cm over it (as the side roads), so no step. `verge::mute` switches the verge paint off beside a gutter. Whole stage with the survey: probe creases p99 0.88/0.85 deg, steps p99 0.2 mm, over 2 mm 0/km (as before), drive finish 901.58 s (baseline 901.57), shots `bake/shots-gutters/`. Unverified: the faint runs (3.9 km), gutters on tight inside bends (the strip ignores the ribbon's inner clamp), house-front gravel or paving between gutter and buildings (not drawn).
- Leaf litter (2026-11-27, `litter.rs`): the woods' floors were green (the photo shows the canopy from above; compare-5 km 8-12), the video's are brown leaf litter. The near ring's photos go towards `LITTER` 1.12/0.92/0.6 x luma held to 32-58 (x0.85; 40-72 read tan under the overcast in-scatter) within 0.7 of each crown's radius, fading out at 1.15; only trees (not shrubs) with more than 3 others within 12 m (a lone tree or a pasture row keeps its grass). Test piece km 9.8-10.8 at 10.0 km: the right bank brown like the video (`bake/shots-litter/`). Drive 901.57 s with yards, rails, verge, grass (full stage before litter; litter is drawn only).

- November foliage (2026-11-27, km 9.8-10.8 piece, `--clouds heavy`, crown regions = top 62 % of the frame minus sky, mean RGB at route 10000/10250/10500/10750): video 86/82/56, before 88/93/63 (greener: G above R), after 86/86/59. Per sheet the render is still lighter at 10000 (89/91/61 against 60/59/44) and darker at 10500-10750 (about 80 against 106). `GRADE_CONIFER` 0.24/0.31/0.26, `SHADE` 0.48/0.50/0.52, `TINTS` now five (olive 2, yellow 3, brown 3, half 2 keeping 50 % of the leaf texels, bare 2 keeping 12 %) with darker warm gains and bark 0.4-0.45: bare and half crowns show the branch structure and trunks. Triangles unchanged (alpha only); one more material variant per broadleaf model (Textures.zip grows). Shots: `shots-foliage/` (before/after).
- Understorey (2026-11-27, Chevron km 7.5-12.5 against the video; `shrubs`, `understorey`, `treeset`): the woods read as parkland, the video's as thicket at eye level. LiDAR (8-40 m off the line, both sides, per 100 m, km 9-12.2): under crowns (a class-4 return of 6 m or more within 2 m) class 0 at 0.3-1 m 200-8800 (median about 2200), class 0 at 1-2 m 70-1500 (about 500), class 4 at 1-2 m 150-740 (about 400), class 4 at 2-3 m 100-1500 (about 700); in the open under 100 in most blocks. Classes 3 and 5 do not occur in SPW's cloud (0.3-3 m: 0, 4, and 1/10 at buildings and bridges). Shrubs per 100 m were 100-560 (median about 300). What dropped it: class 4 under 3 m within a metre of a crown (`TREE_HEIGHT`) and class 0 under 0.5 m. Now in a wood (`wood_cells`: half the cells within 5 m under a class-4 return of 3.5 m) class 0 counts from 0.3 m and class 4 up to 2.6 m; those shrubs carry `fill: true` (the trees JSON keeps it) and are kept within 28 m of the line (`UNDERSTOREY_REACH`, was 40). km 9.8-10.8: shrubs 3521 -> 4875.
  The cloud alone stays sparse (one shrub per 10-20 m² with 2 m spacing), so `understorey::fill` seeds more at build time (`--understorey off` drops it): a 2.2 m grid with 0.6 m jitter under the crowns of `litter::wood_trees` (the leaf litter's own wood test, shared) and 3 m past them within 14 m of the line (scrub at the wood's edge), 4-28 m from the line, full to 14 m then thinning, 55 % kept, 1.6 m clear of any shrub. Sizes by hash: 50 % low 0.5-0.85 m (bracken, brambles), 35 % 0.95-1.5 m (saplings, holly), 15 % 1.6-2.3 m (scrub), taller towards the road; drawn 1.3x. Shrubs with `fill` under 1.5 m drawn use, three in four, brown bracken atlases (`GRADE_BRACKEN`, shrub_02 a and c baked again). Clearance: 4 m from the line, `SHRUB_CLEARANCE` unchanged; no collision. Cards only, 8 triangles each.
  Cost (same flags, no barriers or buildings; whole stage 0.06-13.55 km): 2 119 134 -> 2 237 478 drawn (+118 k, +5.6 %), 75 371 -> 90 164 trees and shrubs (understorey seeds 7848, wood shrubs +6990 over the JSON before). km 9.8-10.8 alone +5 % (a dense wood), km 7.5-8.5 similar. Shots (`bake/shots-understorey/`, video over render, route 10000, 10250, 10500 and 7750, 8000, 8250): before-/c-/d- and before2-/after2-; the wall of scrub at the road (10500, 8000) and the bushes between trunks now read as the video's; bare banks without crowns (10250 right) stay open, the low bracken cards read as flat brown boxes. Unverified: frame time (not benchmarked), the game's lighting, drive over the stage (shrubs have no collision).
- Bracken (2026-11-27): the understorey's bracken cards read as rust-orange boxes beside the road (compare-7 at 10.25, 10.75 km: the hedge's flat-topped rows). Now `GRADE_BRACKEN` 0.26/0.2/0.13 (was 0.34/0.25/0.15) and `BRACKEN_ROWS`, a rounded clump (rows narrowing up top); the shrub cache stamp carries the atlas tag. Piece km 9.8-10.8: low ragged brown clumps (`bake/shots-understorey/bracken-rounded-*.jpg`).
- Verge strips in open pasture (2026-11-27): `STRIP_KEEP` 0.9 -> 0.15; beside fences, hedges and walls all strips stay (12.34 km reads as the video's rough band), in open fields the video's verge is short grass and the strips read as scattered dark wedges (`shots-verge-strips/v3_d01240`).
- Road gain (2026-11-27): the darker near ground raised the exposure, road luma 1.32x the video (compare-8). `ROAD_GAIN` 0.62 on the road's albedo (over `road::DAMP`; gutters follow): compare-10 road ratio median 1.04 (IQR 0.94-1.16), 0.7 gave 1.14.
- Raised asphalt, worn edge, uneven tarmac (2026-11-27, `pavement.rs`, `rbr_btb_writer::{iri, remesh::Layout}`; flags `--road-rough IRI|off` (default 2.0 m/km of the field's own roughness) and `--road-edge off`; both off is byte-identical to the old build, `diff -rq` of a 0.06-2.0 km piece): the carriageway stands about 6.5 cm over the verge and ends in a steep 8-24 cm chamfer, in collision and drawn mesh alike. The remesh band takes a `Layout` (column offsets, relief, allowance, tolerance); `Pavement` puts columns on the edge, adds the relief after the smoothing and before the chord fit, and `ribbon_with` draws the same edges (7 columns, u from the offsets), so the ribbon's alpha edge sits on the geometry. Drop per edge = LiDAR terrain fall over 0.25 m plus `Ditch::edge_lower`, 7-point median, clamped 3-10 cm, 6.5 default; chamfer width 0.08 + 1.2 x drop + noise, clamped 0.08-0.24, crumble about 1.2 cm; relief faded out between 0.7 and 1.2 m past the edge, skipped where the ground rises past the edge (banks) or the edge is within about 1-1.4 m of the driveline (tight bends), flush by gutters, side-road mouths and bridges (4 m taper). Road faces take margin 0.24 so the chamfer keeps the road surface id. Texture: worn-edge band and chips (`road::broken_edge`, chips lighten x1.4). Roughness: octave value noise in map coordinates (cells 1.6-12.8 m, amplitude ~ sqrt(cell), lattice rotated per octave), calibrated at runtime by IRI (`iri.rs`: golden car K1 653, K2 63.3, C 6, MU 0.15, 80 km/h, 250 mm average, RK4; checked against the analytic sine transfer function within 4 %) on a 3 km straight; lane sag up to 8 mm in the interior columns is the rut. Wavelengths under about 1.5 m are not carried by the mesh. Edge drop (cross-section check, LiDAR class 2 median per 0.25 m bin against the built collision, 863 edges): inside 0.5 m against 0.5-2 m outside, real median 6.5 cm, built 5.8 cm (before 4.2); 0.25-1 m bins real 5.5, built 6.1. Collision tolerance 3.5 mm (4 mm gave a 65k cell: the kd split is chaotic). Whole stage, before -> after: road triangles 193 912 -> 200 650, collision triangles 1 308 047 -> 1 308 093, fullest cell 55 389 -> 56 826 of 65 536, creases p99 0.74/0.74 -> 1.14/1.10 deg, over 1 deg 7/8 -> 18/17 per km, stacked 0.80/0.37 -> 0.79/0.47 %, IRI 4.13/4.14 -> 4.53/4.55 m/km (the old mesh was already at 4.1; the field adds about 0.4), autopilot finish 901.715 -> 901.311 s, no stall. Steps over 2 mm: the 16-18 mm kink at 12 582 m is fixed (cause: the walk's allowance was judged by the outer column's offset, so an edge column just past 1.8 m on a bank failed and the band trimmed to under the left wheel track; `Layout::allowance` now gets the inner neighbour's offset; stacked 0.79 -> 0.33 %). Still 1/km (7 events per side of 2.0-5.7 mm against 4 and 2 in the old mesh; 990 at 2.46 km is a crest of a 25 % grade the old mesh also has at 2.2-3 mm, 878, 3033, 4914 are 2.0-3.2 mm); a 2 mm tolerance does not remove them (likely: on sharp grade breaks the chord fit's step is about twice the tolerance; fix with sections forced at high second-difference points or a finer tolerance there, watching the fullest cell; accepted for now). Shots `bake/shots-road-edge/` (base-/new-). Not done: twin ruts, patch edges, short-wave texture (normal map). `examples/lidar_xsection.rs` dumps the LiDAR cross-sections for `RBR_PROBE_XSECTION` (also `RBR_PROBE_STEPS`, `RBR_PROBE_CELLS`, `RBR_PROBE_PROFILE` in the probe).

- Far rings' albedo (`ortho::november_far`, 2026-11-27): the vista and far ring take the near ring's dark step (`DARK_GREEN`, `DARK_OTHER`, `BLUE`); without it the distant fields read as a pale band under the horizon in every compare frame. Piece km 3.8-4.8, weights 0 / 0.6 / 1 against the video at 4.0, 4.25, 4.5 km: 1 matched (the horizon band gone, fields as dark as the video's). Shade and soil still kept far (the canopy is the forest from afar).
- compare-11 (2026-11-27, staging after ditches, far albedo, verge warmth, listed props; before bare crowns): the fields up to the far ring now read as dark as the video's; what stays pale is the farthest ridges (km away), the renderer's overcast in-scatter (`GREY_AIR`), not the stage's albedo. Still apart from the video: leafy dark broadleaf crowns (bare crowns merged after), roadside hedge walls where the video is open (being audited), pale banks in woods, missing farm clutter (wrapped bales, sheds at 1.5-1.75 km).
- Bark hue (2026-11-27, `treeset::BARK_HUE`): bark and twig texels 1.05/0.95/0.85 of their luminance read lilac in compare-12's bare crowns (renderer blue in-scatter); now 1.08/0.95/0.75 (1.1/0.95/0.7 read tan on piece km 11.2-12.1 at 11.6 km).
- Rock faces in cuttings (2026-11-27, `rock.rs`, opt-in `--rock on` (merged off by default: at 11.1 km the face reads as a smooth pale grey-green wall against the video's rough dark rock, the drawn face is the smooth 1 m terrain and the render's luma floor keeps it pale), `--rock-dump FILE` writes the stations and stops): survey of the 273 video frames (every 50 route m): exposed rock only in the gorge, right side, route 9650-11300 m (9650-9700 big mossy dark face, ~8 m; 9750 edge; 10150-10300 grey slate with strata, ~6 m; 10850-10950 mossy outcrop over leaf litter; 11100-11250 grey-brown face, ~6 m); everything else (2500-2600, 8000-8250 ivy, 10050 and 10400-10700 leaf and scrub) is steep soil or ivy bank. Rule (class 2 returns binned 1 m along x 0.5 m across, 0-8 m past the paved edge, over the strip's median height): a chord at least 1 m across, 55 degrees or steeper and rising 3 m or more, in at least half of +-2 stations, over 8 m or more of road. Over the whole stage: 15 runs right (320 m), 2 left (19 m); hits 9665-9695, 9732-9756, 10196-10385, 10919-10927, 11142-11191, 11236-11282; misses 10850-10900 and 10993-11050 (chords of 2.9-3 m, mossy, partly under leaf litter); false or unproven 2535-2589 right (ivy wall, may be rock under ivy), 10456-10518 right (dark steep bank), 3084 and 8517 left. At 45 degrees and 1.5 m it fires on 1766 m right (soil banks stand at 35-50 degrees); LiDAR intensity does not tell rock from ivy. Drawn: `paint` (after `bank::paint`) slate and moss (luma 6-20 over noise, strata bands 0.55 m dipping 0.9 m per m along the road, DXT colours show faint purple/green banding), the rock detail layer forced on faces over 20 degrees, shrubs on a face and trees with their base on its steep middle dropped (364 in km 9.5-11.4). Colour, detail and placements only: collision triangles 207 573 and drawn count unchanged by the paint (857 691 against 860 339 with the dropped shrubs), no probe or drive. Limit: the drawn face is the 1 m terrain's, much smoother and lower than the LiDAR's wall (the verge cut ignores returns over 1 m off the terrain, so the cut does not follow a cutting), so the paint reads only where the terrain is steep (11100-11250 shows a grey-brown face; 9650-10250 stay behind tree crowns). A mesh that follows the LiDAR (drawn-only 5 cm rule fails; it needs a collision change, probe and drive) is not done. Shots `bake/shots-rock/`.
  Follow-up (same day): the purple/green banding was DXT: luma 6-20 through 5-6-5 endpoints (hue spread R/G 0.15, B/G 0.13 after encoding against 0.06 before). Fix: one hue per pixel (slate to moss by a smooth 4 m / 1.6 m noise mask, no per-band hue), luma 24-42 with strata amplitude 0.12, each colour snapped to the 5-6-5 grid nearest in luma and hue (`snap`); a test encodes and decodes a patch and bounds the hue spread (R/G 0.09, B/G 0.05 after). Darker (luma 18-34) failed that test at 0.11. Trees and shrubs are dropped only inside `--rock-bare A-B,...` route metres (Chevron: 9640-9710,10140-10310,11090-11160; 193 in km 9.5-11.4), elsewhere the vegetation stays and the rock is painted under it. Shots `bake/shots-rock/rock-sheet-4-*`: the 11100 face reads grey-green and paler than the video's dark grey-olive (the renderer's floor over a dark paint), 11200 is vegetation as in the video; the face is still the smooth terrain's.
- Species trees and hedge sections (2026-11-27, opt-in `--species DIR`; `species`, `hedgeset`, generator `scripts/track-maker/species-trees.py`): our own parametric branch generator (numpy + Pillow; run `species-trees.py --sources DIR --out DIR [--only oak,..]` for the trees, again with `--hedges` for the sections; deterministic from the model's name). Chosen over Sapling Tree Gen (an extension no longer bundled: a download and its own licence to track, and Blender adds nothing a numpy tube mesh needs; Blender 5.2 is only the preview renderer). A trunk or several stems, limbs on a golden-angle spiral under a crown envelope (conical, ovoid, dome, columnar, spire), three more branch levels (length ratio, angle, wobble, tropism each), tapered tubes (`_bark` limbs, `_twig` fine twigs), and foliage as alpha cards at twig tips (leaf sprays drawn per species with Pillow, lit and shaded rows, bare twig sprays, 4 x 4 tiles of 256 px, the alpha in `<model>_leaves_alpha_1k.png` like Poly Haven's). Species: oak, beech, ash, birch, hawthorn, hazel, Norway spruce (no Douglas fir), each a `field` form (broad, low bole) and a `forest` form (tall, narrow, clear bole), full/half/bare in November colours (2/1/1 models a form; spruce 2 full a form): 7 species, 52 tree models (1.5-2.9 k leaf cards, 43-67 k triangles each, the baker reduces them). Textures: bark colour maps are Poly Haven CC0 (`jolcham_oak_bark_01`, `bark_brown_01`, `bark_brown_02`, `bark_platanus`, `pine_bark`, `bark_willow_02`, fetched with User-Agent `rerbr-track-maker` into `rerbr-tracks/assets/species-sources/` with `SOURCES.json`), tinted per species (birch: the platanus map whitened with drawn lenticels); leaf and twig sprays are drawn by the script (nothing downloaded). Each model's `SOURCE.json` has the asset, url, licence and authors. Outputs `rerbr-tracks/assets/species/<model>/<model>_1k.gltf` + `species.json`/`hedges.json`; never committed.
  Mapping (`species::Set::place`, `--species` replaces the broadleaf and conifer models, shrubs and understorey stay): conifer kind = spruce; broadleaf under 7.5 m hawthorn or hazel; in a wood (`fill`, or 6+ trees in the 3 x 3 cells of 10 m) beech 42, oak 24, ash 14, birch 14; in the open oak 30, ash 26, beech 20, birch 16 (hawthorn 8 under 10 m), weights bent by crown aspect height / width (slender crowns birch and ash, broad ones oak and beech); the wood's tall `forest` form or the `field` form; state from the species' full share (oak .55, beech .7, ash .25, birch .4, hawthorn and hazel .35, half +.1, the rest bare; 60 % of trees take their 40 m cell's draw); model by hash. Own colour, graded by `species::GRADE_*` (broadleaf 0.27/0.27/0.2, spruce 0.17/0.17/0.13) and the `SHADE` twin. Without the flag the build is byte-identical (piece 1.2-1.8 km and 9.8-10.4 km, fresh cache copy each, `diff -r` of the stage folders against the parent commit's binary: identical).
  Hedges (`hedgeset::HedgeSet`, only the assets and a `place_line`; the placement and detection are the other branch's): hawthorn trimmed/overgrown (full, half, bare), blackthorn (half, bare), hazel overgrown, beech trimmed (full, half), 3 and 5 m sections 1.5-2.8 m high, 30 models of 3-21 k triangles (400-1500 cards); a row of stems with their own twigs and leaf clusters, trimmed ones clipped to a box with a rounded top, overgrown ones uneven with a few stems standing out. Drawn as the near model plus one stretched side-view card (`card_count` 1: an atlas that is one square view; a section's length goes in `Placed.width`, so `place_line` stretches sections to fit any polyline and sets height by `size`). Hook: `Models::use_hedges`/`hedges()`, `prototype()` finds their keys. Shots (demo that laid sections 5.5 m off the road, not committed) read as twiggy gappy thickets like the video's hedges, not domes.
  Limits: the far representation is still four 256 px cards of one view each (8 triangles) and the near model is 600 foliage quads and a trunk thinned to 1.8 k triangles in one flat colour (`treemodel`), so at 20-60 m a species crown reads as a flat-coloured mass with the new silhouette and colour, not as leaf clusters, and twigs of bare crowns survive only as card texture; the old tint-and-twig trick looked more twiggy at some distances. Stage size: textures 93 to 163 MB (each model has its own bark, twig and leaf textures and a shaded twin, 104 entries). Full stage (0.06-13.55 km, same flags, `--species` against none): drawn 2 745 299 both (every tree is 8 card triangles either way; near models are 305 k stored triangles against about 200 k), fullest cell 55 389 both, collision 1 308 047 both (vegetation has no collision, so no probe or drive was run: probe creases and steps are the baseline's). Shots `bake/shots-species/*-video-before-after.jpg` (video, before, after; route 250, 1500, 6000, 8000, 10000, 12300): species crowns show real stems, trunk forms, colour mix and spruce tiers, and the demo hedges the thicket look; in the wood at 8000 the broadleaves read as flat coloured masses, spruce too dark and uniform. Unverified: the game's own lighting, frame time, a drive.
- Broadleaf blue (2026-11-27, `TINTS`, `GRADE_CONIFER`): crown pixels (rows 60-300, not sky, 8 wooded sheets 7750-12000) video/compare-12: luma 70/60, saturation p50 0.435/0.237, R/G 1.02/1.00, B/G 0.60/0.81. Hue R/G already matches; the gap is blue, and it is additive: per luma bin the render's B is 8-15 above the video's (dark texels 28/30/24 against 29/29/16, mid 57/57/48 against 56/56/33) while R and G agree, so no texture gain can remove it (tint B already near 0). Tried leaf gains R,G x1.12 and B 0.0455 -> 0.016 (conifer B 0.05 -> 0.03): saturation 0.237 -> 0.245, B/G 0.81, luma 61: nearly no effect. The remaining blue floor comes from the renderer's haze/ambient, not the cards; fix it there (Shots `bake/shots-woods/`: video, compare-12, after).
- Leaf fall toned down (2026-11-27, `leaffall` `COVER` 0.8 -> 0.6, `COPPER` 1.5/0.95/0.2 -> 1.35/1.0/0.35, `BROWN` 1.3/0.9/0.3 -> 1.2/0.95/0.4): compare-13's wooded banks read as uniform orange-red clay (row km 7.75-11); on piece km 9.7-10.6 at 10.0 km they now read muted brown like the video's carpet.
- Blue excess (2026-11-27): near ground at 1.5 km (rows 560-648, 3-10 m) video 44/47/27 against render 43/45/34-37, R and G matched. Read-only trace of `rbr-render` (overcast `sky_light_table` -> `overcast_light`, grey; `day_light` white balance WHITE 1.06/0.99/0.92; GREY_AIR in-scatter about 2 % at 50 m, neutral 150/152/153; `--reflections off`, `--weather dry` unchanged): the overcast light is neutral and the haze small, so it is not an in-scatter floor. But `ortho::BLUE` 0.75 -> 0.55 moved the rendered B by only 1-1.7 of the 7-11 levels (piece km 1.2-1.8 at 1.41, 1.56, 1.71 km), so the albedo's blue is not the lever either (the render lifts a low albedo towards a common level; a near-zero blue still renders about 30). Kept 0.75. `[ReRbrAir]` `aerosol`/`fog_color` are dropped under overcast (`skylight.rs` `.filter(|_| clear)`), `sky_tint` is inert there; `grade`/`saturation`/`exposure` are honoured: a per-stage `grade` LUT (B x0.7) is the remaining build-side lever, untested.
  Stage grade tried (2026-11-27, not adopted): `[ReRbrAir] grade=<name>.png` in `settings.ini` is a 32x256 3D LUT in the stage's Textures.zip, applied in post after tone mapping. A flat B x0.75 yellows the sky (B 186 -> 143); a gain ramped on max(r,g) (0.82 under 0.30, 1.0 over 0.50) keeps sky and road and takes near-ground B error over 1.5/4.5/8.5/10/11.25 km from 6.8 to about 4 (11.25 still +10). Crowns unmeasured. Too small and stage-tuned to bake in.
- Video inventory (2026-11-27, local `~/rerbr-tracks/spa-chevron/inventory/`: `inventory.json`, `catalogue.md`, `stats.json`; scripts `scripts/track-maker/inventory_{tools,merge,catalogue}.py`): 316 spots (every 50 m + 43 at 25 m in villages), `{version: 1, spots: [{route_m, stage_d, video_t, frame, render, setting, verge_left/right, render_summary, objects: [{type, subtype, form?, state?, side, ahead_m, lateral_m, e, n, pos: "est", count?, length_m?, height_m?, status: ok|missing|wrong|extra, note}]}]}`.
- Read by eye (positions rough, `est`); the catalogue ranks asset types by impact and lists patterns and the top 20 spots.
- Ground look: far ridges and banks (2026-11-27; `bank.rs`, `detail.rs`, `litter::Crowns::coverage`, `ortho::november_far`, `leaffall`, `rock`; shots `bake/shots-ground-look/gl-NNNNN-video-before-after.jpg`, 16 spots, full builds before and after on one tree, `--clouds heavy`). Far ridges: the renderer caps them. With the overcast-haze fix, far/vista albedo x1, x0.5, x0.25 and black (piece km 1.0-1.6 at 1260) gave the hill (box 720-1000 x 495-525) luma 110, 97, 89, 82 against the video's 52: albedo is already near the floor (haze plus ambient decide the rest), `[ReRbrAir] reach=60` took 110 to 95 (not adopted, little visible), `exposure` 0.7 darkens the ground and not the sky (not adopted). Kept: `november_far` reads forest off the photo (dark, green over red, 65-90 luma; the LiDAR covers only the corridor, 3.7 x 3.8 km of trees and 5.5 x 6.5 km of cloud, so the far ring has no canopy) and sends it to a warm dark brown-green (conifer under 45 darker): 110 -> 108. Measured stays: ridge render 80-91 against video 28-32 (5950, 6000 right), 95-104 against 49-52 (1260). Banks: the orange/pale slabs were `bank::paint` leaving 10 % of the sunlit photo (strength 0.9) and the paint's own luma, plus leaf-fall copper on top. Now strength 1.0, woodland luminance `WOOD_LUMA` 8 x a three-scale world noise (flecks 0.2 m, drifts 0.6 m, mounds 1.8 m) with fern patches (`FERN` hue), open banks `OPEN_LUMA` 18 with a grass mottle, `EARTH` 1.0/0.95/0.35, leaf fall `COVER` 0.4 / `LUMA` 10 / less red, rock paint luma 12-24 warmer (`SLATE`, `MOSS`; the DXT hue test still passes), `ortho::SOIL_DARKEN` 0.4 at 0.85 (the orange flat strip at 7950), `--rock` on by default with `--lidar` (`--rock off`), and `--woods-detail DIR` (CC0 Poly Haven `forest_leaves_02` leaf litter on the crowns' ground and banks, 1.25 m, and `rock_face_04` on `--rock` faces, 1.5 m; as the grass/rock layers' third and fourth, `Corners` weights R rock ground, G litter, B face; without the flag the layers are as before). Banks render/video luma, before -> after (video): 8450 left 67 -> 41 (34), 8000 50 -> 39 (50), 9750 52 -> 38 (52), 10150 48 -> 33 (58), 10250 58 -> 34 (32), 10300 61 -> 28 (40), 7950 54 -> 51 (61), 9650 (rock face, `--rock-bare 9640-9710,10140-10310,11090-11160`) 43 -> 70 (41: the face is now textured moss but still paler); R/G 1.12-1.35 -> 1.10-1.35 against the video's 0.96-1.14 (still warm). Near spots 4350, 5400, 5950, 9100: render luma unchanged (97, 54, 41-43, 78). Physics unchanged: full stage 1 308 047 collision triangles, fullest cell 55 389, 232 cells, 529 collision objects byte-identical in Objects.zip, ground triangles the same (drawn 2 747 615 -> 2 747 135: `--rock-bare` drops 53 trees); driveline, track.ini, settings.ini identical. Not done: far texture of hedgerows and woods under 3 km, a hue-neutral bank (the renderer's warm balance and light floor keep R/G above the video's), rock in the cuttings the LiDAR rule misses (10050, 10100).
- PICC (2026-11-27, `picc.rs`, `scripts/picc-fetch.py`, `scripts/picc-report.py`; branch track-maker/picc): SPW's PICC (CC BY 4.0, anonymous) is served by `geoservices.wallonie.be/arcgis/rest/services/TOPOGRAPHIE/PICC_VDIFF/MapServer` (layer queries by polyline + 300 m buffer, `outSR=3812`, 2000 a page: no download, no reprojection; province Shapefile/FileGDB zips in 31370 and 3812 also exist, record b795de68-…). `picc-fetch.py ROUTE OUTDIR` saves Esri JSON `layer-<id>.json` (kept in `sources/picc/`, not committed); `picc::read` parses it (no GPKG/GDAL dependency). Chevron, 300 m: poles `POT` 333 (no type; only `PYL` pylon 1 and `PYB` outline), fences `CTR` 2153 (no wire/post type), wall axis `MUA` 260, isolated trees `AIS` 523, hedges `HAI` 766, tree rows `RAB` 87, bank top `TAH` 636 / foot `TAB` 233 / ditch `FOB` 67 (relief lines, "non detailed", no height), buildings 585 footprints (layer 11), bridges, guard rail `SEC` 26. No lisières, no leaf type, no road edges worth reading.
  Reprojection: none needed. PICC's pylon is 0.8 m from the LiDAR pylon; of our 111 LiDAR poles 95 have a PICC pole within 1 m (median 0.40 m, p90 0.74 m, 99 within 4 m). 12 survey-vs-LiDAR building corners not measured (buildings are OSM here).
  Poles: `poles --picc DIR [--picc-bare M]` (opt-in; without it the poles file is byte-identical, checked): a PICC pole that no LiDAR column matched within 3 m is added at its surveyed position when a non-vegetation return >= 4 m stands within 1.5 m (height = top + 0.3), or, with `--picc-bare M`, at M m even with none (thin poles the returns miss; a lamp or sign post is drawn the same). 111 -> 157 (confirmed) -> 339 (bare 8.5; the 187 unmatched are 93 within 15 m of the road; 32 coincide with a video-listed pole, 1 with a lamp). Video poles within 12 m of ours: missing 9/94 -> 17/94 -> 49/94 (PICC alone 49/94), ok 13/49 -> 16, wrong 8/20 -> 9. The poles file carries `credit`, the build puts it in the stage comment and `survey_credit` (also for `--barriers osm+picc`). Full build (flags as the staging build, `--poles` file the only difference): off 111 poles 15 356 poles-triangles, drawn 2 747 615, collision 1 308 047; on (339) 49 688, 2 784 565, 1 311 253. Shots `bake/shots-picc/before-after-NNNNN.jpg` (video, before, after; 4600, 6050, 9150, 12700, 13350): at 6050 the video's pole with its wire (right) appears.
  Data (`picc --picc DIR --out F [--route R --to KM]` -> bake JSON, with `fence_runs` in `--fences` form; never committed): fences: 74 runs, 11 665 m (hand list 15 runs, 1 250 m); against the inventory's wire fences (video positions rough, within 12 m of a PICC fence): missing 67/75, ok 17/17, wrong 7/8; as route-m runs vs the hand list (+-15 m, same side) missing 55/75 (hand list 8/75), ok 15/16; 36 of 69 runs with a video-covered spot have a video fence there (the video lists only part). Banks: `TAH`/`TAB` lines within 12 m of the video's bank spots: wrong 72/89, ok 17/23, missing 8/10. Isolated trees: of 298 `AIS` within 140 m of the route 207 have one of our non-shrub trees within 3 m (226 within 6 m; ours there 195 broadleaf, 31 conifer); only 22 of our 187 solitary trees (none within 12 m) have an `AIS` within 6 m (PICC lists the field trees, not hedge-row ones). Hedges: of 3677 PICC `HAI` 5 m samples (18.4 km) within 140 m, 1340 (36 %) have a shrub of ours within 4 m; 7 778 of 39 072 of our shrubs within 30 m of the route lie within 5 m of a `HAI` line. Walls: `MUA`/`MUG` within 12 m of video wall spots: missing 6/19, wrong 2/3 (PICC has few walls here).
  Barriers (2026-11-27, `--barriers osm+picc --picc DIR`, `picc::barrier_ways`): PICC's fences (`CTR`) and walls (`MUA`) join OSM's, cut to their stretches within 30 m of the route (2 m points; a field fence running off keeps its end by the road), none where OSM maps the same kind within 2 m of the line's middle; drawn only, OSM's shrub drop is not applied to them (on km 4.3-4.9 it took 714 shrubs: PICC fences run inside hedges); ids negative, the stage credits the survey (`survey_credit`). Piece km 4.3-4.9: 57 stretches, 22 808 triangles (whole lines to 120 m: 86, 66 000). Fence wires (OSM's too) are 8 mm ribbons, not 3 cm: the 3 cm ones read as white paddock rails against the video's thin wire.
  Leaf type: not fetched. Copernicus HRL DLT 2018 (confirmed existing on CDSE as `CLMS_HRLVLCC_DLTCL_S2018_R10m_E40N30_…` tiles of 100 km in EPSG:3035; Forest Type `FTY` 100 m) needs an account: the CDSE OData catalogue lists anonymously but `download.dataspace.copernicus.eu` answers 401 and the eodata S3 403; `image.discomap.eea.europa.eu`, `land.copernicus.eu` and `sdi.eea.europa.eu` do not connect from here, `discomap.eea.europa.eu` gave 502. Credit when used: Copernicus Land Monitoring Service HRL.
- Road shape and bumps (2026-11-27, onboard feedback "bumpy, weird shape, edges should be straighter"): (a) `paved::extents` smooths the width (median 31 stations, Gaussian sigma 15 m) and the middle's offset (median 21, sigma 8 m) apart, then edges = middle -+ width/2 (was: each edge median 11 / sigma 4 m); same clamps. RMS of the edges' second difference at 2 m stations (`paved::wobble`, printed in the build log) km 2.8-3.4 / 7.4-8.0 / 11.0-11.6: 0.0297 / 0.0304 / 0.0319 m -> 0.0134 / 0.0141 / 0.0100 m. The world edge's third difference (0.06-0.10 m at 2 m) is the driveline's own jitter, edge offsets add little, so the line is the floor on straightness. (b) Bumps: the roughness field was a small part of it: probe IRI of the built piece was 5.0 m/km at `--road-rough` 2.0 and 4.6-5.0 at 0.5 (LiDAR noise in the band dominates); the band's along-column sigma is now `remesh::Layout::sigma` (default 2.0 m, other converters unchanged), `pavement::ALONG` 4 m for track-maker: IRI 3.7 (sigma 3) and 3.0 m/km (sigma 4), creases p99 1.05-1.37 deg and steps over 2 mm 0-1/km unchanged; a 20 m wavelength swell keeps about 45 % (sigma 4), 10 m is gone. `pavement::ROUGH` default 2.0 -> 1.0. Probe on pieces km 7.4-8.0, 11.0-11.6 (`rbr-ac-tracks prepare` then `probe`). Top-down sheets (`RBR_VC_ARGS="--height 7 --pitch -88"`, segment.sh) show the edges straighter. Not done: OSM width tag as a prior where the strip is noisy (assist only fills missing strips), whole-stage probe and drive.
- Clear verge (2026-11-27, `clearing::clear`, replaces `shrubs::clear_verge`): the old rule measured the nominal line width, not the paved strip, and left trees alone. Now
  every placement is checked against the paved edge (paved width/2 + |offset|, as the build's `clearance`). Shrubs and hedges keep the card (radius >= 0.65, x1.05)
  `SHRUB_GAP` 1 m off the edge: crown cut where it fits, else moved out (radius 0.8, a hedge row lines up into a face parallel to the road), dropped only when the
  move exceeds 2.5 m. Trees: trunk >= 1 m off the edge; a crown starting under 4 m (`CROWN_START` x height; every conifer, broadleaf under 13 m) keeps 0.5 m
  (crown cut to the model's floor, else trunk moved <= 3 m, else dropped); taller broadleaves may overhang. Inside of bends (line radius < 60 m over 30 m): shrubs
  within 2 m of the edge that are taller than 0.9 (drawn ~1.2 m) move back <= 1.5 m, else are cut to 0.9 (never needed in the pieces). Counts (build log `verge:`),
  1.8-2.4: before 111 narrowed / 154 dropped; after 87 narrowed, 143 moved, 6 dropped, trees 13 cut, 6 moved; 7.4-8.0: 148/242/68, trees 66/39/9; 11.0-11.6: 95/234/13, trees 11/14/1.
  Tufts (`grass::CLEAR`) already keep their whole width off the edge. Sheets: `segments/{1.8-2.4,7.4-8.0,11.0-11.6}-vc-{base,b}`, from above `11.0-11.6-vc-top`.
- Verge look and field fences (2026-11-27; `grass.rs` palettes/mix/heights, `barriers::build` fences, `FENCE_POST_COLOUR`): the whole-stage sweep's "orange verge" (render orange share 25 % against the video's 5 %, hue 59 against 69) is not the tufts: masking the orange pixels of the piece 4.6-5.4 sheets shows the asphalt, the shrubs/hedges (dead-leaf tints) and the fence posts, the grass strip between road and hedge was already green. Tufts and strips are still made greener and lower: green palettes less yellow (tips 84-102/112-116/56-62), straw/dead tints browner and duller, tuft mix 58/30/12 % -> 78/12/10 % (grass/straw/weed), strip straw model 18 -> 10 % of strips and 8 -> 5 % dead blades in the green one, tuft heights 0.25-0.55 / 0.3-0.65 / 0.4-0.75 m (were 0.35-0.75 / 0.4-0.9 / 0.55-1.05), strip rows 0.22-0.46 m (was 0.28-0.58), blades 0.003-0.0055 (was 0.0045-0.008), `GAIN` unchanged. Band metric (saturated pixels, rows 520-640, 4.6-5.4, five sheets) hardly moves: render hue 60 -> 61, saturation 0.44 -> 0.45, orange 31 -> 28 % (video 74, 0.33, 4 %); the rest is the shrub and road colour, not grass. Fences (OSM `Barrier::Fence` and PICC): posts 2.5 -> 5 m apart, radius 4 -> 2.5 cm, two wires (0.55, 1.0 m) instead of three, wires now in the dark wire colour (they were steel grey: the white lines), `FENCE_POST_COLOUR` 0.24/0.22/0.20 -> 0.15/0.135/0.12 (hand-list pasture fences too). Video (4850, 5150, 12450): the PICC lines in open fields show as a few thin posts with one or two thin wires, the render's thick pale posts and three wires read as rails. Piece 4.6-5.4: 397 973 -> 381 673 triangles (-4.1 %; the fences' 28 368 -> 11 928; tufts 430 -> 465, a few more now that they are narrower). Not filtered: PICC reach stays 30 m (the far lines are now thin, dark and sparse, near invisible; no systematic miss measured). Sheets `segments/4.6-5.4-vg-before|after`, `12.2-13.0-vg-after`, `7.4-8.0-vg-after`.
- Shrub colour and trimmed village hedges (2026-11-27; `treeset` `GRADE_SHRUB`/`GRADE_BRACKEN`, `shag` tints, `SHAG_WEIGHTS`, `#neat` atlas, `squarely`, `SHRUB_VERSION` 11): the orange in the render's verge was the hedges' and shrubs' dead-leaf tints (the first measure also counted the road; the corridor of 3 m is now masked). Verge band rows 520-640 off the road, saturated pixels (s > 0.2), 5 frames each, render against video, hue / saturation / orange share (hue < 45): 4.6-5.4 km 64 / 0.47 / 23 % -> 75 / 0.48 / 10 % (video 73 / 0.40 / 7 %); 1.8-2.4 58 / 0.47 / 30 % -> 66 / 0.47 / 19 % (video 70 / 0.44 / 2 %); 6.5-7.3 60 / 0.46 / 32 % -> 72 / 0.50 / 12 % (video 76 / 0.40 / 13 %). Brightness kept (value 0.21-0.25 before and after). Done by the atlas tints (olive weights 9 of 13, brown 1, yellow 2, bare 1; tints less orange) and the shrub grade's red cut (0.08 -> 0.07, green up); saturation is not moved by it (the band is mostly grass and ground; a bluer grade lowered it 0.01 and raised the orange share). Hedges within `NEAT_REACH` of a building use `#neat` atlases (3 of the willow models): every row full, clipped to a box (sides 4 %, flat top at 22 % of the card), holes filled from the neighbouring foliage, no twigs, dark green leaf tint. Triangles unchanged (same cards). Not done: card angles along the hedge line (they stay hashed, so a run is a row of boxes, not one wall), saturation to 0.33.
- Near models over the road (2026-11-27; `clearing::blocks`, `treeset::vertices`, `Roadside::probe`): the whole-stage sweep's slabs at s 11000 are near models of small broadleaf models (`island_tree_03` is 2.6 units tall) scaled x15 to LiDAR heights (a 38.7 m tree 7.7 m from the camera): the 1800-triangle trunk's vertex clustering gives edges of 1.4 m median, 2.6 m max, so limbs are flat brown slabs, and its low limbs (to 17 m reach below the crown base) cross the road. The clearing's rules are plan-only and use a guessed `CROWN_START`. Now each near tree's real vertices (size, width, turn, sink) are tested against the road: any between 0.3 and 4 m over the road's surface (the road's z at the nearest segment, so a bank tree is measured against the road) and over the asphalt or within 1 m of the paved edge (`BLOCK_LOW/HIGH/SIDE`) draws that tree as its cards. Counts, near models swapped to cards: 10.6-11.4 78 trees, 7.4-8.0 68 (of ~21 k drawn as cards plus models); stored model triangles 129 209 -> 125 056 at 10.6-11.4. Open: boughs of scaled-up small models above 4 m are still flat slabs (the card of the swapped tree is bark-textured, the model's trunk is one flat colour); the tall broadleaf's crown starts at 0.3 of its height whatever its height.
  Follow-up (same day; `Entry::coarse`, `COARSE_EDGE`, `TALL_BROADLEAF`/`TALL_BASE`/`TALL_START`): (a) a near model whose flat trunk's median triangle edge at the tree's size is over 0.5 m is drawn as cards (`trunk_edge`, metres at size 1 per prototype x size: tree_small_02 0.073 m, so over ~7 x, trees over ~31 m; jacaranda 0.51 m, every tree). (b) A broadleaf of 20 m or more takes only models whose foliage starts at 0.4 of their height or more (tree_small_02 0.44; the jacaranda's starts at 0.21, and as the broadest it took 80 % of the tall ones) and `crown_fit` no longer enlarges them down to 0.3 (`crown_start` 0.5 for them, so the model's own 0.44). The clearing's 0.3 rule is unchanged. 10.6-11.4: 3404 of 22889 trees in range are near models, stored model triangles 125 056 -> 120 801; s 11000 shows bare boles with the crowns above, the left trunk is the one card.
- Far grade, hills at distance (2026-11-27; `ortho::november_far`, `far_pasture_and_contrast`; sheets `segments/6.6-7.2-vl-{before,a,b}`, `4.0-5.0-vl-c`, `12.2-13.0-vl-c`): forest darker and browner (`FOREST` 1.2/1.0/0.45, luma 2 + 0.28 l, conifer 1 + 0.18 l, cooler, strength 1.0), far pastures x0.6/0.72/0.5 (`FAR_PASTURE`), and an unsharp mask of the luminance (radius 4 px = 16 m, gain 1.4, `CONTRAST_*`). Hill at s 7000 (render box 650-780 x 1115-1135, video 700-780 x 462-485): render luma 115 -> 109, local gradient 16.7 -> 19.6-20.5, video 75; the hill stays blue-grey: the renderer's haze and ambient floor decide the luma (as above, albedo to black reaches 82), so the albedo cannot close the gap. Vista and far tiles are 4 m/px (144 px with margin per 512 m), as the photo's detail allows; no resolution change. Not done: Crequy reference render, lighting-side haze (renderer).


### Forest edge with depth (2026-11-27)

- Cause of the flat wall: LiDAR crown regions tile the canopy, so cards within a few metres of the road abut into a curtain, over a solid understorey fill that hides the trunks. Cards from 5-20 m seen face-on read as panels.
- `treeset::EDGE_REACH` 16 m, `EDGE_WIDTH` 0.62-1.0, `EDGE_THIN` 0.35 (`edge_narrow`, `edge_keeps`, used in `build.rs` around `Models::place`): card trees within the reach are narrowed by a per-tree hash share (sky and dark show between crowns, depths vary), and 35 % of understorey fill shrubs there are left out (trunks show). Writer, clearance rules, colours and tall views unchanged; triangles fall (piece 7.6-8.2: cards 168 k -> 158 k). Sheets `segments/{7.6-8.2,11.2-11.8,9.2-9.8}-fe-a` (before: `7.6-8.2-fe-base`, `analysis/sweep-4`).
- Not tried: trunk cylinders under cards, more card views, horizontal cards, a darker interior; the near card of a tall broadleaf at 2-3 m is still a pale-bark panel (bark colour lighter than the video's).

### Tree card fidelity (2026-11-27, branch track-maker/tree-fidelity)

- Cause of the beige/pink planes (sweep d08000 left, d07500): bark and twig texels of the broadleaf cards (`TINTS` `bark` 0.4-0.45 of luma, bare crowns 8 of 20 weight, twigs grown over the crown) render at 129/106/85 against leaves at 70/70/43; a tall bare crown seen at 2-10 m is a bark-coloured sheet. Not the near model (its trunk colours are 10-35), not the atlas filler (leaf-coloured). Probe: `bark` 0.2 made the plane dark brown with visible twigs.
- `bark` now 0.25 in every tint; `crown` module on the atlas after the cache (no cache bump): `finer` (leaves half the size: the crown's dense middle shrunk 2x and tiled over the crown box, cut to the old silhouette; broadleaves only), `shade` (top 1.15, bottom 0.8, inside -0.35 x density^2, mean kept), `bleed` (empty texels take the neighbouring leaf colour up to 6 texels, so mips and stretched edges do not mix in the picture's mean).
- Sheets `segments/7.5-8.8-trees-before` and `-trees-a` (at 7500, 8000, 8500, 9000), `3.0-4.0-trees-a`: no pink planes; crowns have lit tops, darker undersides. Triangles unchanged (piece 7.5-8.8 drawn 571 948, tree 155 624 both; geometry untouched, whole stage stays ~2.94 M).
- Tried: `COARSE_EDGE` 0.3 (near models to cards): the right bank became one flat card wall, reverted to 0.5.
- Still open: right canopy reads a uniform olive-brown mass (near trunks are flat dark slabs, cards face-on); conifer walls lack trunks; needs better source models (a real oak/beech/spruce with fine leaves, or the `--species` set) rather than scaled tree_small_02.
