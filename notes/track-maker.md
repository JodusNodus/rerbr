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
- Wallonia open LiDAR (2021-22, 0.5 m DTM/DSM) and orthophotos: exact products and terms not verified.
- OSM is ODbL: credit it; share-alike applies only if derived data is distributed.
