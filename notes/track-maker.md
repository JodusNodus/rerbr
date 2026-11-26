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

## Modules

`project`, `crs` (WGS84, Belgian Lambert 2008 EPSG:3812, stage frame), `lidar` (LAZ classes, intensity), `dem`
(GeoTIFF), `osm`, `ortho`, `route` (OSM routing, then snap to the LiDAR road), `profile` (width, camber, crown, verge,
ditch, smoothed height, added roughness), `terrain` (fine near the road, coarse tiles beyond), `cover` (classes to
`ReRbrLayer` materials, surface ids, grass map), `trees` (canopy height minus terrain), `buildings` (OSM footprints
plus LiDAR heights), `stage`, `check`, `fetch`, `cli`.

## State (2026-11-26)

- `crates/rbr-track-maker` (`rbr-track-maker build --route R --from KM --to KM --cache DIR`): `geo` (EPSG:3812,
  matches SPW's ArcGIS GeometryServer to 1 mm at four points across Belgium), `pmtiles` (v3 by byte range), `dem`
  (Terrarium WebP tiles cached as `<cache>/dem/<z>/<x>/<y>.webp`; the Python reference's two pixels 264.41 and
  270.94 m reproduced), `build` (1 m ground grid within 60 m of the line, 4 m to 150 m, `remesh` road band, road ids
  within half the width else ground, every ground face touching the band settled onto it; flat grey and green), `cli`.
- First slice, Chevron km 7.8-8.8 (the Xhierfomont hairpins), width 4.5 m: built in 5 s (about 30 z17 tiles);
  199 k collision triangles (14.6 k road), 218 k drawn; largest collision cell 63 627/65 536 vertices (the hairpins
  fill one 300 m tile). Headless autopilot (`--btb 41 --surface tarmac`) finishes in 71.95 s, within about 1 m of the
  line but for the last hairpin (steering at full lock, 2.9 m wide at 4-5 m/s), 0.1-0.4 m above the driveline
  throughout. Launcher id 1321535 under the player's `tracks/TM_chevron_hairpins`.
- Seen in the chase shots: the road and grass right on the terrain; road edges a sawtooth (faces classed one by one);
  the hairpin apex reads wider than 4.5 m (faces within half a width of either leg); nothing past 150 m (empty
  horizon); no trees or objects.

## Pipeline

fetch, route, profile (fit to raw ground points, not the gridded model), `remesh::build`, cover, trees and
buildings, write (writer's meshes, textures, collision, `driveline_ini`, `pacenotes::notes_with`, `spawn_ini`,
`write_provenance`), check.

## First milestone: one Chevron kilometre

Exit: driveline within about 0.5 m of the real road centre; no vertical-acceleration spikes on smooth tarmac;
a crest, a junction and a fast kink feel right against onboard footage. Checks: `stage-sweep.sh` autopilot, collision
holes, vertical acceleration along the line, driveline against the ortho road, pacenote sanity, frame time, fixed
viewpoint shots (`preview::viewpoints`).

## Open

- Road roughness: LiDAR does not resolve bumps under about 0.5 m, so the spectrum is a tuned parameter.
- Assets: no game or community assets may be used; an owned tree/prop set is needed (2-3 conifers, broadleaf, billboards).
- Collision cells near the vertex limit where the road folds (hairpins): split tiles or narrow the fine ground there.
- Road width is a constant; no trees or objects. Drawn picture (2026-11-26, km 7.8-8.8): the road is a ribbon of its own (section per metre, 5 columns, heights from the collision surface + 2 cm); every band and ground face is ground material; coarse cells beside fine ones are fans on the fine lattice (no seam crack); draw-only vista to `--vista` (3000 m, z13 terrain, 16-32 m cells by a 150 k triangle budget, 0.6 m under the near ground). Collision unchanged at 197 920 triangles.
- OSM is ODbL: credit it; share-alike applies only if derived data is distributed.
