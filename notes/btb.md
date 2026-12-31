# BTB stages

BTB (Bob's Track Builder) stages in the `RX_CONTENT/Tracks/<folder>/` folders of a RallySimFans install, which its `rbr_rx.dll`
plugin plays. Code: `crates/rbr-btb` (`track` the folder readers, `classic` the `trk`/`mat`/`dls`/`lbs`
builders, `ksh` the collision meshes, `ids` the RSF stage ids, `xfile`/`xform` the meshes; tests `crates/rbr-btb/tests/`). Facts with their evidence, one line each.

## Sources

- One folder per stage under `<root>/RX_CONTENT/Tracks/` (72 locally), opened by `track::scan` when it holds a
  `track.ini` (all do, exact lowercase names, no case variants needed).
- `track.ini` `[INFO]`: name, physics (`gravel` 40, `tarmac` 19, `snow` 12, one `Gravel`), author, version,
  splashscreen (69 folders), date (49), comment, length km; `countrycode`/`surface` on a few (`particles` too, no longer read).
- `spawn.ini` `[SPAWN]`: `m00..m11` identity, `m15` 0, `angleY` 0 in every folder, `angleX` 0 but for `Circuit ACCT Ivato` (0.0075); the cache carries only
  `m12/m13/m14`, `angleX` and `angleZ` (the lbs rotation is `(angleX, angleZ, 0)`).
- `driveline.ini` `[DRIVELINE]`: `count` and that many `K<i>` 8-float points; the eighth value is 0 in every folder.
- `settings.ini` `[SETTINGS]`: only `sunDirection` (period decimals, comma list); every file carries the same
  commented-out alternatives.
- `objectlist.ini` `[OBJECTS]` count and `[Object_<i>]` in order (`Visible` 0/1, `DrawInstanced` 0/1, `Moveable` 0,
  `ShadowCaster` 0, `CollisionModel` -1/0/2, `colBox` triple): 552 `CollisionModel=2` objects across the install.
- `materials.ini` `[MATERIALS]` count, `MAT_<i>` names, one section per material: `effectName` (12 `BTB_*`),
  `techniqueName` (`Default`, `DefaultUp`, `Transparent`, `TransparentUp`), `ambient` always `0.4,0.4,0.4,1.0`,
  `SpecularPower`/`SpecularColor` with decimal commas, texture paths (absolute author paths the game never reads).
- `mat.ini` `[MAPS]` count and `[MAP<i>]` `data0..data15` rows of 16 cells (values fit `u8`).
- `pacenotes.ini` `[PACENOTES]` count and `[P<i>]` type, distance, flag; five folders hold more `[P<i>]` than `count`.
- `people.ini` `[PEOPLE]` (ReRBR's own file, converted stages only): `count` and `K<i>=role, x, y, z, u, v`, the role `spectator`, `marshal` or
  `photographer`, the feet as `driveline.ini` has its points and where the figure looks on the plan (`rbr_btb::people`).
- Numbers are written with the author's locale (`LODOut=2679,576`, `SpecularColor=0,4235294,...`), but the plugin
  reads them in the C locale (`FUN_10008bc0`): `colBox` and `sunDirection` with `sscanf("%f, %f, %f")`, `LODIn`,
  `LODOut` and `distance` with `sscanf("%f")`, so commas separate: `colBox=0,15, 1, 0,15` is (0, 15, 1)
  (`track::scan_col_box`) and `LODOut=2679,576` is 2679 (`track::scan_float`). How the effect loader reads the
  `materials.ini` colours is not known; `track::decimal_floats` reads them with decimal commas.
- Text files are bytes decoded lossy (non-UTF-8 `track.ini` names exist), sections/keys first-match
  case-insensitive, headers only at line starts: `rbr_formats::ini` gives Windows-identical sections here (no
  indented headers or comments in any folder).
- `track.ini` `[INFO]` `circuit=1` (ReRBR's own key, which the plugin does not know): the stage is a circuit. Its
  `driveline.ini` is a closed ring (the last point repeats the first, distance the lap length) and `classic::trk` writes
  `trk::CLOSED_LINE_WORDS` on the first record; `rbr-standalone --laps` plays it (`notes/gameplay.md` "Sessions and circuits").
- With `circuit=1`, adding `free_roam=1` under `[INFO]` starts untimed driving from Rally without the Circuit
  feature flag. There is no countdown, pace call, ghost, wrong-way warning or timed finish. Explicit `--laps`
  still selects timed driving. See `stage::free_roam` and `Game::with_free_roam`.
- `Objects.zip`/`Textures.zip`: the `.x` meshes, `.xform` placements and textures ([Meshes](#meshes)).

## Built files

- The plugin builds `CACHE/trk.trk`, `mat.mat`, `dls.dls`, `lbs.lbs` (19 folders cached locally): the builders
  return bytes identical to every cached file (`tests/tracks.rs`).
- `.trk`: one `(3,0x14)` driveline chunk (first seven `K` values as `f32`, the `u16`s zero) plus one `(3,0x16)`
  chunk (a `u32` mesh count plus the `ksh.ksh` mesh bytes; four cached folders build it empty).
- `(3,0x16)` is `ksh.ksh` verbatim after the mesh count ([Collision meshes](#collision-meshes-ksh)); `classic::trk_from` builds the whole `.trk` from the track alone.
- `.mat`: nine entries (`dry`/`damp`/`wet` by `new`/`normal`/`worn`, 11 space-padded characters) with identical
  runs: `[MAPS]` count runs of 16x16 cells each, in `data0..data15` order, no tail. ReRBR's own `damp<j>`/`wet<j>`
  rows in `[MAP<i>]` (converted stages; a missing row the `data<j>` one) fill the damp and wet entries, so wet
  weather reaches the physics (each `_Dry` material's `_Damp`/`_Wet` are the next two ids, 26 of 26 in 1.02's
  table); the 19 caches stay byte-identical.
- `.dls`: a fixed 299-byte `MINAATAD` template (version 18, constant trigger-data/channel/trigger/camera words,
  `Driveline\0` plus `299 300\0\0` name block) holding the first `count` notes as the `Driveline` set's marker keys
  (`tag`, `flag`, `f32` distance); only the note count and the offsets vary.
- The plugin always reads `pacenotes.ini`, never the `pacenotes1_*` or `*TeamSumppu.ini` copies some folders keep
  (`Pirttikulma snow`'s copy holds count 196 against the cache's 211; most copies are byte-identical).
- `.lbs`: 144 bytes, a `(2,11)` start chunk (identity matrix with the spawn translation, the position twice, `(0,
  angleZ, 0)` rotation), then empty `(2,10)` and `(1,0)` stubs the game never dispatches (the retail `lbs` parser
  reads only the first two chunks: the stub is not valid retail geometry).
- Missing-newline quirk glues `69[MAP1]` onto a `data15` line (`Kinamba Yala`, `Olocau Gatova`, four more folders):
  that `[MAPn]` is not a section, the trailing token still reads 69 (`atoi`), and the map reads zeros.
- Duplicate `[MAP<i>]` sections keep the first (`Sagen Sweden 2012`'s cache proves it: five `[MAP0]`s, the first wins).
- A missing map or row reads zeros (no oracle for the uncached folders with missing rows: `Pirttikulma` MAP14,
  `Sarvana`'s empty second MAP24, `Pirttikulma snow` data12 rows).

## Generated pacenotes (2026-11-25)

`rbr_btb_writer::pacenotes::notes` (AC imports, DR routes without calls, DR's crests and jumps) is fitted against
Luppis V3's notes: `Rules` holds the constants, `corners`/`crests` the detection, `notes_with` the calling. Fit data:
the RSF install's classic stages (driveline of the `.trk`, resampled to 2.5 m with a Hermite spline: the classic lines
are 7 to 25 m apart, the generator wants 2.5) and BTB stages with a LuppisV3 file in MyPacenotes (name match only):
317 stages, 299 after dropping 18 whose notes were made for another line (a permissive detection finds under 80 % of
their corners); fitted on 239 (4/5 of them by order), evaluated on 60. A human corner is a note whose 1.02 stand-in
(`type`, or the `type` word when `flag` has 0x4000) is a corner tag 0-11, 25, 26; crests 16, jumps 20; flags are read
from the note and the modifier notes within 1.5 m (`TIGHTENS*`, `LONG`, `VERY_LONG`...). A match is within 30 m on the
same side.

- Placement: Luppis puts a call where the curvature first reaches 0.4 of the corner's peak (at half the peak the human
  call lies 2 m before it, MAD 6 m; from the corner's start 9 m after, MAD 8 m; DR's own convention is the start).
- Corners: runs of curvature over 1/900 m cut at valleys under 0.25 of the peak, at least `2.6 * R^0.57` m long (R the
  tightest radius, 20 m window) and 3.5 degrees. Held-out: corner recall 76 to 86 %, precision 80 to 82 %, count ratio
  1.05 (the old 400 m, 15 degree rule on the same lines: 76 %, 80 %, 0.96).
- Grade by `R / sqrt(turn degrees)` up to 1.3, 3.3, 7.7, 17.5, 31, 150 (hairpin, 90, K, medium, fast, easy; flat above):
  exact 44.5 to 50.7 %, within one grade 89.6 to 91.9 %. Radius alone fits 50 %, adding the turn 52 %; entry speed
  from a lateral-grip profile, run length and a short-window radius add nothing (a 53 % ceiling on the matched
  corners: Luppis grades by eye).
- `long`: grade K to fast, cut from a run of 90 m or more: precision 36 %, recall 62 % (base rate 14 %; AUC 0.84 on
  radius, turn and length). `tightens`: tightest radius 20 to 130 m, 45 degrees or more, entry radius 1.2 times the
  tightest, tightest after 0.4 of the length: precision 39 %, recall 38 % (base rate 19 %; AUC 0.73: curvature alone
  does not say where a codriver tightens; without the shape conditions recall is 59 %, precision 35 %). `cut`/`dont
  cut` (4 and 7 % of corners) are not generated: nothing in the line separated them.
- Crests: convex runs under 370 m lifting the car 0.5 g at the profile's speed, jumps from 0.9 g: crest or jump found
  38 % at precision 27 % (from 73 % and 9 %: the old rule called 7 times Luppis's count), jumps alone 33 % and 37 %. Human crests and jumps are sparse (1.5 per stage) and the height profile says little about which
  are called; the rest is not recoverable from the line.
- DiRT Rally's calls (72 routes, 4970 corner notes): the generator finds 75 % of them (72 % before) at precision 84 %
  (91 %), 98.6 % of them on the call's side; DR's calls are fewer than Luppis's, so precision falls as recall rises.
  Routes with calls keep DR's corners; only crests and jumps come from here.

## Collision

`rbr_btb::col::build_with(track, d3dx)` writes `CACHE/col.col` byte for byte (19 of 19 cached folders, `tests/col.rs`; 0.2 to 1.9 s per
stage, Sagen Sweden 2012 the slowest). `rbr_rx.dll` addresses are RVAs from the base 0x10000000; the pipeline is
`ColSplit` 0x10022c10 (`col.cpp`) -> gather 0x10022770 -> `Split` 0x10025e80 -> `DumpCol` 0x100243a0.
- Solids wound inside out (ours, 2026-12-27): the stage's own `.col` is `col::build`, the plugin's with every closed solid
  that looks inwards turned round (`inside_out::turned`). The mesh collides with a face's front alone, so such a solid
  stops nothing. Of the 41 installed stages with their source, six have any: the Playground 3,930 (its tree trunks, since
  0.42), Spa's Chevron and Theux 229 each, Spa 147 and Wanne 144 (prop boxes), Thizy 1. Yards, pits, ground patches and
  meshes with a hole stay as they are. The track maker winds them so: `propmodel::collider`, and `village::face` in the
  Playground.
- `CollisionOnly=1` (ReRBR's key, unknown to the plugin) puts a `Visible=0` object's faces in `col.col` too: an undrawn collision mesh (converted stages).
- `ReRbrInstanced=1` (ReRBR's key, not BTB's `DrawInstanced`) opts an object into the renderer's GPU instancing: one mesh,
  a transform per placement ([Drawing](#drawing)). Where no object has it, objects of 8 or more placements are instanced
  (`RBR_BTB_INSTANCE`).
- `SunCascades=0` (ReRBR's key) keeps an object out of the sun's three near cascades; the far layer, the lamps' map and
  the bakes still take it. Absent, it casts, as every object did before: `ShadowCaster` stays unread, since all 72
  folders write 0 on every object (140785 of 140857; none 1) and still need their shadows. Converted stages write it on
  their forest back from the road (`beamng-rbrbtb`): Sadamine's 6 M-triangle forest at its start (1250x2054 Ultra, wet,
  16:58) cascades 0.40/2.37/1.38 to 0.28/0.74/0.49 ms, the bench 93/62 to 120/71 fps (avg/1 % low); the road and the
  trees by it keep their shadows, the slopes back from it lose their dapple. 36 reference shots byte-identical
  (2026-11-09).
- `tracks`: the player's folder (the launcher's and converters', one function, `player`) and its `tracks` folder,
  `tracks/<stage>/` with no `RX_CONTENT` level (2026-11-16, was `converted/RX_CONTENT/Tracks`). Any BTB stage dropped
  there is listed, with a synthetic number (its RSF id needs the install's stage list); the converters write there
  (`rbr-ac-tracks` for Assetto Corsa, [assetto.md](assetto.md); it was `btb-converter`, its own repository, from 2026-11-09 to 2026-11-18).
- Faces: objects with `CollisionModel=0` and `Visible` not 0, in `objectlist.ini` order, clone by clone (gather 0x10022770); the
  clone count is the `.xform` size / 64 (`ini` `cloneCount` ignored: Crastazza `obj_124_2` has 22 matrices, `cloneCount=5`).
  `Visible=0` objects are absent (Le barrage des gorges `wall39_*`, bounds differ at the root without this).
- A mesh whose `VertexDuplicationIndices` point forward or at a non-original vertex (`indices[i] > i` or `indices[indices[i]]
  != indices[i]`) never loads, so its objects give no faces (Crastazza `VWPassat` cars and `Fence_marshall`; the same files hold
  `FreeLander`s with valid indices that load). Faces with two equal vertex indices are dropped (Myllylahde, 12 faces in one cell).
- Vertices (GetMeshFaces 0x10021fa0): record order `(v0, v2, v1)`; UVs likewise, a mesh without UVs reads 0. Windows D3DX hands out every
  non-zero position one ulp smaller (bits minus one, 34883/34883 on Dylanda, all 18 Windows caches); UVs are exact. An exactly
  identity matrix (x87 compare, 0x10023340) skips the transform, else `out = (x*A + y*B) + (z*C + D)` over the file matrix
  columns `A=m[j], B=m[4+j], C=m[8+j], D=m[12+j]` in `f32` (D3DXVec3Transform), then y and z swap.
- Wine's D3DX (`Kutemajarvi 1994`, cache of 2026-10-15; the other 18 date from 2025 and March 2026): positions are the file's floats,
  the sum is `((x*A + y*B) + z*C) + D`, and no triangle gets a map index (`D3dx::Wine`).
- Nodes: bounds are `(centre, half extent)` over the vertices, `f32`, `(min+max)*0.5` and `(max-min)*0.5` (0x10025250). A node with
  fewer than 9 faces is a leaf. `SortFacesRightLeft` (0x10025650) takes the AABB of the face centroids (`((a+b)+c)/3`), the
  longest axis (ties lowest) and puts a face right when `centre > centroid`, else left; a side left empty retries axes 0, 1, 2
  with the same centre.
- Regions (0x10025b60, 0x10025e00): a split node is a region node when both half extents x and y are below 100, or it holds
  fewer than 600 faces, or a child is a leaf; its two children are the cells, in preorder. A leaf child has no cell: its
  faces are not in the file.
- Main tree (0x100241c0, 0x10025c60): root, then per non-leaf node a child pair `{bounds, count 0, pointer}` in preorder
  (pointers from the tree root, 0x40 per pair); under a region node the pair are placeholders `{bounds, 0x200000, 0}`.
  Header `{OC7R, 0x10, cell count, table offset}`, the 0x30 root block `{0x304, 0, 0, 0x30, 0x30, 0, 0, 0x30, 0, 0x30, 0, 0}`,
  the tree, the cell offset table, the cells.
- Cell (0x10026860, 0x10026470): `{0x104, graft path, vertex count, 0x14, tree rel}`, three vertices per face (no dedup) in
  leaf preorder, the root `{bounds, 0x200000, 0x20}`, then each node's child pair followed by the children's subtrees; a
  leaf holds its 18-byte triangles padded to 4. The graft path is the depth in the top byte and, LSB first, one bit per step
  from the root (right child 1).
- Triangle: three `u16` indices of the first table entry with the same position and UV (exact `f32` equality, kept to 16
  bits: a cell over 65535 vertices wraps), in the order `(rec1, rec0, rec2)`; `0x422f` twice; the map index twice (0 for
  none); then `nibble[k]` for those entries twice, `nibble = (u8)(int)(u*15) | ((int)(v*15) & 0xf) << 4` (truncating; the
  low byte of `u` is not masked, so `u*15 >= 16` reaches the high nibble; the entry named by the wrapped 16-bit index
  supplies the UV). The caches of Le barrage des gorges and Ulu Karagita hold such wrapping cells.
- A converted stage (any `CollisionOnly` object) writes a cell that would wrap with each distinct (position, UV) once,
  in first-occurrence order, up to 65536 (about six times the faces of a shared mesh); the loader uses only the
  vertices' address. `col.rs` unit test; the 19 caches stay byte-identical.
- A converted stage's region whose child holds more distinct corners than that is split further instead (`Node::settle`);
  where one half of such a region is a leaf (stray triangles far off) the node becomes its other half, since no cell
  holds a leaf's faces. Other stages keep the plugin's regions. Thizy converts whole at 637 cells, largest 45,978.
- Map index (0x10021fa0): the mesh's first material name -> its `materials.ini` section -> the base name of `diffuseTexture`
  -> the first `mat.ini` `[MAP<i>]` whose `texture=` base name matches (case-insensitive). The material has no texture
  when `Textures.zip` lacks the file (Kuri Bush 1 `OBJ_RALLY`, Mattila `Blank_255_255_2555`) or it is a `.png` (Olocau
  Gatova `texture0.png`, `texture01.png`) or its file name holds a space (`gras laub.dds` of Burgknop reverse, `casas de
  abajo.dds` of Subida a la Manzana; their caches write 0 where the index would be 143 and 235): then the index is 0.
- An object whose `.x` is not in `Objects.zip` is skipped (scene and col): `Anavasi Portarias`' `obj_242_0` (a
  `CollisionModel=0` object) leaves no trace in its cache, and `Sprint Limnis Plastiras`, `SSS Lilaia` miss meshes too.
- Caches older than their sources are no reference (2026-11): `Burgknop`'s `objectlist.ini` is 11 minutes younger than its
  cache (col differs), and for 65 of 105 cached folders `pacenotes.ini` is younger than the `dls.dls` (re-saved by the
  pace note tool: `Burgknop reverse` has 224 notes against 102 cached; `Alakyla SPRINT` has a pair in the other order).
  `Track::source_newer_than_cache` excuses a mismatch in the tests; a mismatch with older sources still fails.
- Not reproduced (no case in the 19 caches): the plugin drops a region whose subtree face count differs from the node's
  (`ColSplit` loop), a split that leaves a side empty, a root that is a leaf or a region.

## Stage ids

- RSF stage ids (1000 and up) per folder, first evidence wins (`ids::match_ids`): a `<id>_*.png` splash picture in
  the folder, a `rallysimfans_personal.ini` `[stage<id>] name=<folder>` entry, else a `stages_data.json` name
  matching after dropping a trailing `-`, lowercasing and accent-folding.
- Older non-BTB stages reuse names, so ids below 1000 never count: `Makkola` is also 549, `Nechanice - Presin`
  also 560.
- 70 of 72 folders match; unmatched: `BikolTardos12` (the json's `Bikol Tardos`, 1002) and `Myttaala Gravel` (the
  json's `Myttäälä`, 1059).
## Collision meshes (ksh)

`rbr_btb::ksh::build(track, D3dx)` rebuilds `CACHE/ksh.ksh` (`WriteKSH` 0x1001dee0 of `rbr_rx.dll`), the `(3,0x16)` mesh bytes of
`trk.trk`; `classic::trk_from` wraps it. `tests/ksh.rs`: 19 of 19 cached folders identical in ksh and trk (placement key words masked).

- One mesh per `CollisionModel` 1 or 2 object, in `objectlist.ini` order (counts equal in all 19 caches; no `CollisionModel=1` object
  exists locally, it only sets the first flag byte); `CollisionModel` 0 and -1 objects go to `col.col`, never here.
- Mesh: `.ksh\0`, six flag bytes (`CollisionModel == 1`, then zeros), `u32` 0, `u32` 8, 8 corners, `u32` 12, 12 faces (tag byte 0, then
  `a, c, b` of the fixed box triangle table `FACES`), `u32` clone count, placements `{key, pos, scale, quat}` of 44 bytes.
- Clones = the `xform` matrix count (file size >> 6, as `ReadClones` 0x1001dc40); a missing xform file is one identity clone. The ini
  `cloneCount` is not used (equal in all 19 caches anyway).
- Placement key: the address of the matrix in the plugin's heap (`0x78B5D350`, +64 per clone, other base per run): not reproducible,
  written as 0, the tests mask it. Nothing reads it (`rbr_formats::trk` skips it); the physics uses
  a mesh's key only as `host.interactive_handle(object.interactive_id)` for kinds other than 0 and 5 (`stage::wants_handle`), and handles
  come from the `.lbs` `(1,6)` records, which a BTB `lbs.lbs` lacks, so any key resolves to no handle. The object kind is the first flag
  byte: 0 (static) for `CollisionModel=2`, 1 (cone) for `CollisionModel=1`: `wants_handle` is false for all local meshes.
- `colBox` is read by `sscanf("%f, %f, %f")` (`FUN_10008bc0`): `0,1, 3, 0,1` is (0, 1, 3), the commas are separators, not decimal
  commas (`track::scan_col_box`). Evidence: first corners `(-0, -1.5, -0.05)` of that box.
- Box corners `(a, b, c)` = colBox: `ex = a*0.5`, `ey = c*0.5`, `ez = b*0.5` (f32), corner bits x:1 y:2 z:4, `x = ∓ex`, `y = ∓ey`,
  `z = -ez * 0.1f` (corners 0-3) or `ez + ez` (4-7); `-0.0` stays for a zero extent.
- Without `colBox` (31 objects, La Serra): the `.x` bounding box, positions after the D3DX load shift (nonzero float bits - 1), min/max
  and `c = 0.5 * (min + max)` in the file frame, corner `i` = `(min|max) - c` by bits x:1 y:2 z:4, written `(x, z, y)`.
- Placement: position `(m12, m14, m13)`, scale `(|row0|, |row2|, |row1|)` with `|v| = sqrtf((x*x + y*y) + z*z)` in f32 steps (x87
  at 24-bit precision under Direct3D), quaternion `D3DXQuaternionRotationMatrix` of the raw scaled matrix then
  `D3DXQuaternionNormalize`, written `(x, z, y, -w)`.
- Float rules: all arithmetic is f32, no fused ops. Native reproduces all 41804 placements of the other 18 caches, Wine all 3490 of Kutemajarvi.
- Two D3DX builds produce the caches (cache file times: Windows' 100 ns stamps vs Linux nanoseconds): `D3dx::Windows`
  (14 caches, `d3dx9_30.dll` from a Steam prefix, 2388176 bytes) and `D3dx::Wine` (Kutemajarvi 1994, built 2026-10-15 under Wine's
  builtin DLL). The tests use whichever reproduces the cache.
- Native `D3DXQuaternionRotationMatrix` (x87, 0x443258; the CPU variants do not replace it): `trace = (m11 + m00) + m22`; if `trace > 0`:
  `r = sqrt(trace + 1) * 0.5`, `w = r`, `inv = 0.25 / r`, `x = (m12 - m21) * inv`, `y = (m20 - m02) * inv`, `z = (m01 - m10) * inv`; else
  with `d = [m00 - m11 - m22, m11 - m00 - m22, m22 - (m11 + m00)]`, `i` = first largest (`d0 < d1` picks 1, then `d[i] < d2` picks 2),
  `(j, k) = (i+1, i+2) mod 3`: `r = sqrt(d[i] + 1) * 0.5`, `q[i] = r`, `inv = 0.25 / r`, `q[j] = (m_ji + m_ij) * inv`,
  `q[k] = (m_ki + m_ik) * inv`, `w = (m_jk - m_kj) * inv`.
- Native `D3DXQuaternionNormalize` (SSE2 variant 0x6117fd, selected when the CPU reports SSE2): `l = (x*x + y*y) + (z*z + w*w)`,
  `r0 = rsqrtss(l)`, `s = (3 - l*(r0*r0)) * 0.5 * r0`, each component `* s` (the x87 generic one is not what the caches used:
  18% match). `ksh::rsqrtss` reproduces Intel's instruction: table over exponent parity and the top 10 mantissa bits, entry =
  `1/sqrt` of the interval centre rounded to 12 mantissa bits (0 differences over all 2048 entries and 200000 random inputs on an
  i9-13900HX); AMD's table differs, an AMD-built cache would not match.
- Wine: `trace = m00 + m11 + m22 + 1`; if `trace > 1`: `s = 2*sqrt(trace)`, `x = (m12 - m21)/s`, `y = (m20 - m02)/s`,
  `z = (m01 - m10)/s`, `w = 0.25*s`, else `D3dx::Wine`'s `math.c` branches on the largest diagonal; normalise by dividing by
  `sqrtf(((x*x + y*y) + z*z) + w*w)`. Unverified: the D3DX load shift under Wine (Kutemajarvi has no mesh-bounded box).
- Open: the sscanf float conversion is assumed correctly rounded to f32 (MSVC's may round via double); `colBox` with fewer than three
  numbers falls back to the mesh box (no local case); a mesh with several materials or unusual `.x` positions was not seen.

## Meshes

BTB ("Bob's Track Builder") stages draw from `RX_CONTENT/Tracks/<folder>/Objects.zip` (`Objects/*.x` meshes,
`Objects/*.xform` placements), placed by `objectlist.ini` `[Object_<i>]` entries (`file=<mesh>` with no extension,
`xform=<placements>`); readers `rbr_btb::xfile`/`rbr_btb::xform`, test `crates/rbr-btb/tests/meshes.rs` (`RBR_RSF`).

- Every `.x` of the install (60973 files in 72 tracks) starts `xof 0303bin 0032`: binary, 32-bit floats; no
  `txt `, `bzip`/`tzip` or `0064` file exists, and the reader does not decode those (they report `Unsupported`).
- Each file declares its templates inline and holds one unnamed top-level `Mesh`; no named objects, references or
  `Frame`s occur.
- Declared templates: always `Vector`, `MeshFace`, `Mesh`, `MeshNormals`, `ColorRGBA`, `ColorRGB`, `Material`,
  `MeshMaterialList`, `TextureFilename`, `VertexDuplicationIndices`; `Coords2d`/`MeshTextureCoords` in 60452 files
  (521 meshes have no UVs); `VertexElement`/`DeclData` in 18170, `FVFData` in 1035 (disjoint).
- Every polygon is a triangle (14,302,088 faces, all size 3); `Mesh::triangles` fans them.
- `MeshTextureCoords` holds one UV per vertex whenever present; no file has two UV sets inline and no
  `MeshVertexColors` template occurs anywhere (no vertex colours).
- Each `MeshMaterialList` has one material and all face indexes are 0; every `Material`'s face colour, power,
  specular and emissive are 0, so the material is just its `TextureFilename`.
- A `.x` texture name is a `materials.ini` section (`texturashierbapop\Materials\a2a23561` is
  `[texturashierbapop\Materials\a2a23561]`, giving the BTB effect, technique and `diffuseTexture`); the only
  exceptions are Cauterets' `...\vieuxpylone\mat*` names and one La Serra name, which have no section.
- `materials.ini` `[MATERIALS]` maps `MAT_<i>=<section>[-blend<N>]` (e.g. Pirttikulma's
  `MAT_0=Tiet\Materials\Leveasora_tumma6.dds-blend24`); the `.x` names match the section part, never a `-blend`
  variant. Some `MAT_` values dangle (30 tracks, e.g. Bareyo's `WP\Materials\piedra-blend2` with no `WP\Materials\piedra`
  section): what the game falls back to is unexplained.
- `DeclData` holds 7 element patterns of BTB `VertexElement {Type, Method, Usage, UsageIndex}` (always `Method` 0),
  e.g. `{(2,0,6,0),(2,0,7,0),(1,0,5,1)}` in 10324 files; the payload length always equals the `D3DDECLTYPE` widths
  times the vertex count, consistent with tangent/binormal/extra-UV/blend streams (`Usage` 5 with `UsageIndex` 1..3
  reads as further UV sets), but BTB's own `Type`/`Usage` numbering is not confirmed against its source.
- `FVFData` codes are 258 (926 files) and 514 (109); the payload is always 2 and 4 DWORDs per vertex respectively,
  i.e. one and two further 2-float UV sets next to the FVF texture-count bits.
- A `.xform` is raw 4x4 row-major `f32` matrices (Direct3D order: translation in elements 12..14); every length is a
  multiple of 64 and every matrix ends in 1.0 (4,671,721 placements in 141,350 files); `xform::parse` errors otherwise.
- All 140,785 `objectlist.ini` `file=`/`xform=` names resolve to `Objects/<name>.x`/`.xform` case-insensitively.


## Playing

Evidence: the reverse-engineering report of `rbr_rx.dll` (Q2). Code: `rbr_btb::stage`, the launcher's `btb.rs`.

- The plugin makes the game load retail map 41 variant M and replaces only `Maps\track-41_M.{lbs,dls,col,trk,mat}` (hooks on the file opener `0x401c28`, `0x46a481`, `0x49f433`); it forces map number 41 at the track start (`10003c40(0x1660804, 0x29)`). Everything else stays retail map 41's there: `track-41_M.fnc` (fences, physical), `.ini`, `_textures.rbz`, `Tracks.ini [Map41]` (particles), `TrackSettings41.ini`, the season rows, ghosts and times by map number.
- ReRBR has no file opener to hook, so a BTB stage is a stage of its own (2026-11-04), a folder stage like a community one: the number is its RSF id (`ids`), else `1_000_000 + FNV(folder) % 1_000_000` (`btb::synthetic`), the name `<files>/btb/<folder>/track-<number>_M` (`stage::stage_name`; one variant, the files do not depend on the weather). The number is a `u32` everywhere it is stored (stage name, the ghost header's map word and `_NN.ghc` names, `community-records.ini` sections, the `pfresult.rst` row id).
- The surface is `track.ini` `physics=` (`E14_4a1330`, 0x4a1330: 0 gravel, 1 tarmac, 2 snow; gravel when `physics` is missing), passed as `--surface`.
- `rbr_btb::stage::prepare(track, number, out)` writes `track-<number>_M.{lbs,dls,mat,trk,col}` (`classic` `lbs`/`dls`/`mat`, `trk_from`, the `col`) and map 41's `.fnc` and `.ini` copied from the install and `btb.ini` (`[BTB] folder=`, `stamp=`) into `out`, `<files>/btb/<folder>/`. The plugin rebuilds them on every load; we keep them while `btb.ini`'s `stamp=` (the build number and the track folder's file names, sizes and times) matches, which saves 0.5 to 2 s a Start. `stage::source(folder)` reads `btb.ini` back (the renderer's and the particles' hook). ReRBR never writes the game folder.
- Map 41's fences, `.ini` and characters stay, as under RSF (user decision 2026-11-04, so a BTB stage looks and collides as under RSF): `prepare` copies the install's `track-41_M.fnc` and `.ini` (`stage::RETAIL`, one place to drop them) next to the generated files, and the characters' script folder, smoke and the physics' `objects_before_car` go by `SKY_MAP` (`--btb 41` sets `Race.map`). `rbr_formats::stage_files::file` has no fall back to `Maps\` (nothing else used it). The `.lbs` has no characters of its own.
- Weather: the stage offers all of map 41's rows (every variant, good and bad) as a season of its own (`Season::of_btb`): the rows keep their words under the stage's number, the weather's letter is M (the one stage file) and the sky section is the row's own words in map 41's `TrackSettings.ini` (`Weather::section(season)`, `Season::sky`). Physics inputs (wear, wetness, wet meshes, the `.mat` entry) come from the row as for any stage. `rbr-standalone --btb 41` makes the season from the retail table.
- Own weather (ours, 2026-11-24): `track.ini` `[INFO]` `weather_good` and `weather_bad`, each a map 41 weather row (`41M_hazy_clear`, case ignored), put that row at the head of the stage's good or bad list
  (`Season::with_own`, applied in `Catalog::Map::season` and `rbr-standalone`'s `race_weather` through `stage::own_weather`). Absent or an unknown word: map 41's lists as before. A converted DiRT Rally stage writes them (`notes/dirt-rally.md`).
- `[ReRbrAir]` keys of a stage's `settings.ini` (`track::Air`, all optional, absent leaves the frame as it was; `fog_color`, `aerosol` and `reach` are no longer read since 2026-12-03, the climate of the stage's country sets the clear air, `notes/renderer.md`): `mist`, `sky_tint`, `north`, and, on top of the weather's own grade, `saturation` (x the
  post saturation, 1 neutral), `exposure` (x the metered exposure's scale, 1 neutral) and `sun_tint` (the sun's colour, a tint of unit luminance, applied to the stage's direct light after the white balance, by day only) and `sun_stops` (stops a fully sunlit day is exposed down under our sun lighting, `post::SUN_EXPOSURE` 1.5 when absent; the cloud share still scales it).
  `grade` (2026-11-24, opt-in; a 32 x 256 RGBA PNG in `Textures.zip`, x green, y blue * 16 + red, 32 x 16 x 16 nodes): a colour look-up table `Atmosphere::grade` that the post pass applies last, to the finished display-coded frame (after the tone curve and the saturation; `post.wgsl` `graded`, one trilinear 3D sample a pixel, only when the key is set: a stage without it draws as before, byte-identical; an HDR display's part past white is kept). The importer writes DiRT Rally's day palette in it (`notes/dirt-rally.md`).
- Presentation borrows map 41's through one constant, `stage::SKY_MAP` (and `SKY_STAGE`, `track-41_M`): the sky sections and the wind (`TrackWeather`). The time of day's site is the stage's own (2026-11-20): `track.ini` `latitude`/`longitude`, else `countrycode`'s region, else the RSF stage list's `short_country` for its number (the launcher's `btb::list`; the viewer's `parse_args` since 2026-12-03, through `RBR_RSF`), which also picks its climate (`relight::climate`) (`relight::site`; `rbr_render::stage::btb_track`, the launcher's `time_of_day::site`). 
- Records and ghosts are the stage's own number's, in the player's normal records folder, like a community stage's (`community-records.ini`, `rb_<number>.gho`, `_NN.ghc`); it has no `times.ini` reference time (a map 41 stage did inherit its 168.00 s). The jump start is armed whatever the number (`Game::with_forced_jump_start`, `rbr-standalone --btb`): a retail or community stage arms it when `number % 10 < 8`, and the plugin's map 41 always was.
- `.col` is `rbr_btb::col::build`; every folder is offered (a build error shows at Start).
- `lbs::parse` accepts the stub `(1, 0)` chunk (a zero count, no sky word) so the boot reads the start location; `rbr-standalone --surface gravel|tarmac|snow` is the surface override.
- Country (launcher's stage browser, the championship's location): `track.ini` `countrycode` (11 of 159 folders), else the RSF stage list's `short_country` under the stage's id; the folder names' `[Country]` prefixes (87 folders) are not read.
- Launcher: Start passes `--surface`, `--btb 41` and the usual `--saves`/`--profile`.
- Own-number stages (2026-11-04, Yaris Rally2): Hokkara Gravel (1055) and Pirttikulma (1103) finish on map 41's good row 98 and its bad row 102 (wet), with the record under `[1055]`/`[1103]` of `community-records.ini` and no inherited time; 24 fence posts (map 41's), 0 missing textures.
- Autopilot drives (`--autopilot --boot`, NGP car 2, row 98) finish Hokkara Gravel and Pirttikulma snow with their splits (2026-11-03); on Ulu Karagita the autopilot leaves the faint savanna track at 3262 m at some speeds (12, 14, 24 m/s; 18 passes): the collision there is smooth and the `.col` the cache's.
- Particles (ours, 2026-12-02): a BTB stage's spray, dust and skid marks are the built-in ones, by surface; `track.ini`'s `particles=` and the `PS_*` choice (`btb_particles`) are gone.

## Drawing

`rbr_btb::scene` (`Scene::load`, no renderer types) turns a folder into meshes, materials and placements; the renderer's
`stage/btb.rs` builds a `Stage` from it (`stage::load` takes it when the stage's folder passes
`track::is_track_folder`, i.e. `<RBR_RSF>/RX_CONTENT/Tracks/<folder>/track-<n>_<L>`, or a prepared folder naming its source: [Playing](#playing); `load_textures` likewise).

- Load: `Scene::load` parses the `.x` files on every core, each worker with its own handle on `Objects.zip`. Viewer
  load to the first frame (warm cache, 32 threads, 2026-11-18): Mont Ventoux (AC, 16,494 files, 1 GB) 30.5 to 6.9 s,
  Sa Calobra 8.0 to 2.0 s, Pirttikulma 1.1 to 0.7 s; renders bit-identical.

- Frame: `.x` vertices, `.xform` matrices and `spawn.ini` are already in the renderer's stage frame (Direct3D, left-handed,
  y up, placed `p * M`); no transform. The driveline (`z` up) is `(x, z, y)`, as the classic `.trk`'s. Evidence: the
  placement translations of Pirttikulma span x -384..3578, y 0..165, z -2920..2482 and its driveline `K0`/last point
  (463.8, -2918.6, 123.7)/(3545.4, 2459.1, 145.0) sit at stage (463.8, 123.7, -2918.6)/(3545.4, 145.0, 2459.1), inside
  that box; with the driveline points as camera positions the road is under the eye in every shot; the spawn lies ahead of
  `K0` along its tangent (Ulu Karagita 71 m, Bareyo 100 m, Pirttikulma 610 m) and `angleZ` is the yaw, car facing
  `(sin yaw, 0, cos yaw)`, the way the driveline runs.
- Effects (the `FX/*.fx` sources; every `.fx` is `texture * (0.4 + max(0, N.L))`, `L` toward the sun = `-sunDirection`,
  cull none, no fog): `VertLerp` blends `diffuse` and `secondDiffuse` by the mesh's `BLENDWEIGHT` (the `DeclData` usage 1
  stream), the second texture on the last UV set; `MultiplyAdd` is `diffuse * multiplier + additive` (UV sets 1 and 2);
  `Bump` takes the normal from `normalTexture` in the `DeclData` tangent frame; `Specular` adds
  `specularTexture * SpecularColor * pow(N.H, SpecularPower)`. UV set order after the diffuse: bump, specular, multiplier,
  additive, lerp (`Effect::uv_slots`; the `DeclData`/`FVFData` patterns agree for every mesh). `Up` techniques light with
  `N = (0, 1, 0)`. `Transparent`: pass 0 alpha blended without depth write, pass 1 alpha test `>= 200` with depth write.
- Textures: `Textures.zip` holds `.dds` (some uncompressed `X8R8G8B8`), and 1310 `.jpg`, 16 `.png` and one `.bmp`
  (Crastazza's ground, 24-bit) that materials name (`tarmac4.jpg`): `scene::TextureFiles::read` decodes them to a
  plain-texel `.dds`. Materials name textures by author
  paths; the file name matches the archive ignoring case (or the stem with `.dds`).
- A transparent material's draw (`scene::alpha`: opaque, cut-out, translucent) is read from its texture's alpha; BC7 is
  decoded when a block is of modes 4 to 7 (2026-12-10; it was taken as opaque, so DR2's BC7 decals and tree billboards
  drew solid). Scotland 04's 358 textures classify in 1.8 s of one thread. The foliage and grass texel tests
  (`foliage::texels_at`) still skip BC7.
- Drawn: diffuse, the lerp (vertex alpha is the weight; the renderer's second texture also multiplies it by the second
  texture's alpha, which BTB's does not), `Up`, cull none, the vertex colour holding `(0.4 + N.L)` for the unenhanced
  draw; the renderer's own light, shadows and sky otherwise. `Transparent` by the diffuse texture's alpha
  (`scene::alpha`): translucent (part-transparent texels outnumber the clear ones: glass, flags, wire mesh, skid marks)
  as the two passes; cut out (leaves, grass) as one alpha-tested draw, kept over 127 (ours: blended, the fringe wrote
  no depth and the temporal anti-aliasing carried it by what lay behind, so plants ghosted; alpha tested, they take the
  renderer's foliage light); opaque as one solid draw.
- Sky domes: 43 of the 72 folders' skies are ordinary objects, a box 10 km across with a sky texture (Crastazza, Cueva
  Santa, Savo, Pirttikulma's `sky16`). A solo placement with faces 50 m over five driveline points is drawn in the sky layer;
  the renderer's dome test (`sky_dome`, here passing over the driveline: the terrain runs past the dome's edge) then
  leaves it out of the shadows, the sky's occlusion and, under `Enhance::lighting`, the frame. Drawn as the stage, it
  roofed it: the ground went black under `lighting`. The renderer's driveline test is the same 50 m over each point
  (2026-12-03): it had asked for the stage's highest mesh, and Bareyo's `sky14` cap (397 m, a 399 m mesh under it)
  stayed drawn under `lighting`, its fisheye texture a tile of ovals across the sky.
  Approximated: `MultiplyAdd` draws its diffuse (the multiplier/additive UV sets cannot share a draw's two texture slots);
  `Bump` and `Specular` only under our lighting (below). Not drawn:
  `BTB_Sky` meshes (7 in two tracks; the renderer's sky stays), the 139 meshes whose texture name has no
  `materials.ini` section (Cauterets' `vieuxpylone`, one La Serra), invisible objects. Pirttikulma's own sky
  (`Taivaita\Materials\sky16`, `BTB_Diffuse`) is an ordinary object, a sky dome (below). No wear, light maps,
  characters or fences of its own for a BTB stage (the stage draws its own objects; map 41's `.fnc` fences are drawn); the weather is the sky map's sections.
- Ground (ours, 2026-11-18): the opaque draws of `CollisionModel=0` objects are the near ground (`DrawState::ground`, a
  retail block's list 1 draws), so the terrain detail, the wet film and the grass field take them; before, none did
  (the ground was found by the mip bias, which BTB draws lack). Retail frames byte-identical (41M, 10O, dry and wet).
  A converted stage (any `CollisionOnly` object) draws none of its collision: there a placement is ground when over
  half of up to 64 of its triangles lie within 0.25 m of the collision surface (`btb::on_ground`). Tried and dropped:
  the converter marking its physical drawn meshes (`Ground=1`): AC tracks often collide with meshes of their own that
  are never drawn (Riudecanyes' `riu_physical.kn5`), so Coll de la Teixeta marked 61 of 1721 drawn objects and none of
  its road (39k ground triangles against the sampling's 140k), and BeamNG's drawn and collision meshes are apart too.
  Open (2026-11-21): with a 25 m collision corridor, large terrain objects lie mostly off collision and are not ground,
  so Gunma's olive hillsides get no grass, detail or film.
- The film's road (`puddles::Roads`): the surfaces do not tell a BTB road from its ground (Cueva Santa's fields are 53
  `Tarmac_Fine_Covered`, 234k of 288k ground triangles; converted Coll de la Teixeta is all AC's `KRB`, 37), so only
  ground showing a road texture within 10 m across and 2 m up of the driveline takes it. A road texture is under 2 or
  more driveline points and under at least 0.15 of those it lies within 10 m of: the roads 0.29 to 0.99 (Teixeta's
  road is 38 baked tiles of 6 to 81 points each), the ground about them 0.02 to 0.06 (Cueva Santa's ditch 32 of 1833,
  Hokkara's forest 58 of 904). A texture may be an atlas of the road and its verges (Bareyo: road strip 81
  `Tarmac_Medium_Covered`, verges 133/141 `Dirt`), so a triangle keeps its own surface's share (no vote by texture):
  Bareyo's dirt verges take half the film, as dirt does elsewhere.
- Load (320x180, best of 2): +0.5 to 1 s; with the grass field, which BTB stages lacked, +1 to 2.6 s (Crastazza 5.0 to
  6.2 s, Muracciole 9.7 to 12.3 s).
- LOD and size: placements of instanced objects aside (below), each placement is expanded into world-space vertices (88-byte renderer vertices), grouped by
  128 m cell (a placement over 150 m half extent is a mesh of its own: the terrain tiles) and by `LODIn`/`LODOut` in 50 m
  steps (`Lod::Band`, the draw's distance from its mesh's bounds centre; a solo placement's `LODOut` counts from its
  radius too), both ends 1.5 times the source's (`btb::REACH`, 2026-11-18: AC conversions' cells came in whole, 60 to
  100 px tall at 1080p, at their 1000 m cap; +0.2 to 0.7 ms on Ermita and Pine, Bareyo II and Norrlands Sprinten
  unchanged). `LODOut` is under 500 m for 64775 of 140785 objects across the install, so the band matters. Worst
  expanded tracks (Transparent drawn twice where the texture has alpha): Kaihuavaara 2022 3.38 M vertices, 2.60 M
  triangles in 7070 meshes (peak 0.85 GB in a viewer screenshot); Stoccareddo II 3.79 M vertices, 1.99 M triangles, 1270
  meshes (peak 1.3 GB); Pirttikulma 1.18 M vertices, 0.74 M triangles. Load to the first frame 5 to 9 s on those. A view
  draws 60 to 350 k triangles.
- Instancing (ours, 2026-11-24, `stage/placed.rs`, `renderer/placed.rs`): an instanced object (visible, 2 or more
  placements, no collision, half extent within 150 m, a material that neither hides nor grows grass) keeps its mesh
  once in its own space, a model per layer (a translucent mesh's cut-out and blended draws differ), and one 64-byte
  `Instance` per placement (three matrix rows, `to_sun`, an `Up` flag) at vertex locations 11 to 14, plus a 16-byte
  header at 15 (`placed::Header`). Which objects: `RBR_BTB_INSTANCE` `off`, `asked` (those with `ReRbrInstanced=1`) or
  `auto` (8 or more placements); unset, `asked` where any object asks (the converters' stages), else `auto`.
  `vs_main_placed`/`vs_clouded_placed` place position and normal, light the colour as `world_vertices` does, and give each
  placed vertex what the expanded vertex gets: the ground's normal under the placement on the cut-out draws
  (`on_foliage`), the plants found at the model's median placement scale, the crown of its tree found among the
  placements in the world (`placed::crowns`, binding 22: RSF trees are cards of 8 to 30 vertices whose crowns form only
  across objects), and its own baked ambient: every placement is expanded into packs of its own for the sky occlusion
  and bounce bakes, read back into 16 bytes a placed vertex (binding 21, `placed::Ambient`) and dropped. Exact within
  2 M placed vertices (`EXACT_VERTICES`, 32 MB, the smallest models first); past that a placement takes the mean of
  two probes (the middle of its box and over it at its top, facing up; the middle alone until 24 Dec 2026: every tree past
  the limit, trunk and all, was as dark as its innermost leaves, most of a track maker stage's) and its model's own crowns (DiRT Rally Finland route_0: 199 of 367 models exact,
  2.1 M records). `sunlit` and `stage_lamps` take the instanced groups too (golden hour flipped 6.78 to 18.23 h
  without). Not taken: the bounce's surface draw (trees send no light down), `relight::fit` (Stoccareddo II's strength
  0.547 to 0.476, RMSE 0.00 on the shot), grass occluders (excluded by eligibility).
  Auto against off (1280x720, all enhancements, 0.5/2/4 km): Pirttikulma RMSE 1.55/0.84/1.35, 0.24/0.07/0.12 % of
  pixels off by >16; Kaihuavaara 2022 0.27/0.46/0.51, 0 %; Stoccareddo II 1.46/5.39/0.45, 0.02/1.71/0.01 % (the 2 km
  bank's tufts); the one probe a tree had given 3.7 to 6.7. Viewer to the screenshot, peak RSS, against the expanded
  build: Pirttikulma 2.9 to 3.0 s, 651 to 602 MB; Kaihuavaara 2022 3.6 to 3.9 s, 1004 to 846 MB (1.15 M records);
  Stoccareddo II 3.8 to 3.8 s, 1240 to 1213 MB. Retail shots RMSE 0 (37 of `data/shots.json`, the 5 BTB ones too).
  Asked objects against the one probe: DiRT Rally Finland route_0 RMSE 4.7/4.1/5.3 (bushes and crowns darker inside);
  Roure's oak at 35 m 6.2, where expanding it (`off`, 9.3 GB) is 5.6 from the probe and 7.4 from this (leaf order and
  crowns merged with the CSP cards differ; mean brightness within 0.2 of 255 of both).
- Load: the sky's occlusion and the ground's bounce bake 1 km tiles; a BTB stage's terrain runs kilometres past the road
  (Cueva Santa 221 tiles, a retail stage about 10), so both bake only the tiles within 1 km of the driveline
  (`sky_occlusion::REACH`; Cueva Santa 31, Crastazza 54 from 121 with its dome out). On a live start at 4K with the
  textures upscaled the bakes took 10 to 22 s before (2026-11-03). The first load of a stage also upscales its textures
  once (`upscale`, cached).
- Pictures: `stage_picture::btb_picture`, RSF's `rsfdata/images/stage_images/<id>.png` for the stage's id, else
  `track.ini` `splashscreen`, else the folder's first `.jpg`/`.png` (76 of the install's 159 folders show one; the 83 without, of the 87 added 2026-11-12, hold no picture); the
  launcher's preview, else `driveline.ini` from above; the viewer's loading screen.
- Bump and highlight (ours, 2026-11-19; with `Enhance::lighting` only, the plain draw keeps the vertex `0.4 + N.L`): a
  `Bump` material's `normalTexture` gives the normal per pixel (`bumped` in `shader.wgsl`: red and green x and y, z rebuilt,
  the slope doubled as the `.fx` does, `bumpNormal.xy * 2.0`) in the frame of its uv on screen (Schuler 2013), not the
  mesh's `DeclData` tangents (no vertex room); it lights the sky, sun and lamps, the shadows keep the face's normal. On
  `uv1`, so not where the lerp holds it with another set. A `Specular` material's opaque draws add
  `specularTexture * SpecularColor * pow(max(0, N.H), SpecularPower)` in the sun's light past the shadows
  (`with_highlight`; map uv in the vertex `specular`, which on a cut-out marks our plants, so not there). Only the effect
  turns it on: Crastazza writes `SpecularColor` 0.86 on its plain `BTB_Diffuse` materials. Across the install 1412
  materials are `Bump`, 778 `Specular`. Mattila's own normal maps are near flat (stddev 4 to 10 of 255 about 127):
  310,749 bumped triangles, 346 pixels of 0.9 M changed at 1280x720. The maps are kept out of the upscaler.
- `ReRbrEffect=<effect>` (ReRBR's own key, which the plugin does not know): the effect ReRBR draws in place of
  `effectName`, every input on UV set 0, no tangent streams; a converted stage's normal map and highlight under a plain
  `BTB_Diffuse` (`scene::Material::first_uv`), the slope as authored. Written by `rbr-ac-tracks`
  ([assetto.md](assetto.md#normal-maps-and-highlights-2026-11-19)).
- `ReRbrBumpScale=s` or `=u,v` (ReRBR's own): the normal map is read at its uv times this (`scene::Material::bump_scale`,
  `NormalMap::scale`); written with a decimal point, as `decimal_floats` reads `2,5` as 2.5.
- `ReRbrLight=a,d` (ReRBR's own): factors on the sky and bounce light and on the sun's (`scene::Material::light`, default
  `1,1`; `stage::Light`, `mode.tint`, `own_light`). The plain path takes their mean. Retail stages have no key.
- `ReRbrBumpUv=1` (ReRBR's own, with `ReRbrEffect`): the normal map reads the mesh's second UV set (`scene::Material::bump_uv`;
  an `FVFData` block, `XMesh::uvs2`), for per-tile meshes whose UV set 0 is the tile texture's.
- `ReRbrOneSided=1` (ReRBR's own; `scene::Material::one_sided`, `DrawState::cull_back`): the faces are not seen from behind.
  Some walls hold each face twice, once a side, and drawn from both sides the wrong one's light shows. The plugin draws
  both sides.
- `ReRbrMeasured=1` (ReRBR's own; `scene::Material::measured`, `DrawState::measured`, `mode.tint.w`): the textures hold the
  surfaces' real reflectance, and `albedo_remap`, for textures painted for a dim baked light, leaves them: with
  the easing a grey road line (0.31) was drawn darker than its road (0.22).
- `ReRbrSheen=<roughness>[,<strength>]` (ReRBR's own, with `ReRbrEffect`; decimal points): the material's dry road sheen
  (`scene::Material::sheen`, `Surface::sheen`), strength 0 to 1 the share of the way from the diffuse (1 physical, as the
  retail roads); without one `LEGACY_SHEEN_STRENGTH` 0.1, what the AC import wrote before the key carried it (user
  decision 2026-12-17: installed imports keep their look unimported; a new writer gives its strength). The retail roads' rough dielectric (sky reflection, GGX sun) on the
  bumped normal, drawn where the collision surface under the vertex is tarmac (`Vertex::wet`, `puddles::mark_roads`), in
  place of the highlight there. Needs the own light; the viewer marks the roads for it without the grass.
- `ReRbrWater=<u>,<v>` (ReRBR's own; decimal points): the mesh is drawn as the original stages' flowing water
  (`scene::Material::water`, `water_flowing` in `water.wgsl`, with its reflections), in place of the section's textures, which
  a ReRBR without the key draws. The pair is UV set 0's scroll in coordinates a second (`0.0,0.0` still water); UV set 2's u
  is 0 at the shore, where the water fades out, and 1 in open water. Draw only: what a wheel meets is the collision
  surface under it (157, `Water_Surface`, splashes). The Playground's river and pool use it.
- `ReRbrLayerDiffuse`, `ReRbrLayerMask` (file names), `ReRbrLayerDetail=a,b,c,d` (four names), `ReRbrLayerScale=` (eight numbers, the
  `(u, v)` multiplier of each detail, decimal points), `ReRbrLayerMagic=` and, for details in world space,
  `ReRbrLayerWorld=ox,oz` (ReRBR's own, with `ReRbrEffect`; `scene::Layers`, `stage::Layers`, `layered` in `shader.wgsl`): an Assetto Corsa
  multilayer material the renderer sums per pixel, `diffuse * (R*mask.r + G*mask.g + B*mask.b + A*mask.a) * magic` in display
  values, the diffuse and mask at `uv0`, each detail at AC's world `(x, z) * scale` (`x` = stage x + `ox`, `z` = -(stage z +
  `oz`)) or, without `ReRbrLayerWorld`, at `uv0 * scale`. `diffuseTexture` stays the bake of the same sum (the first texture:
  the grass and ground detail read it; a reader without these keys draws it). Ignored unless every file is in `Textures.zip`.
- `ReRbrLayerUv=1` (ReRBR's own, with the `ReRbrLayer*` keys; `scene::Layers::uv`, `stage::Layers::uv`): the mesh carries the layers' own coordinates in
  UV set 1. A detail without `ReRbrLayerWorld` reads them times its `ReRbrLayerScale` pair; the diffuse and a mask stay at `uv0`. Without
  `ReRbrLayerMask` (allowed only with this key) the weights are the vertex's: UV set 2 holds the second and third layers' `(u, v)`, set 3 the
  fourth's `u`, and the colour is the chain `mix(mix(mix(L1, L2, R), L3, G), L4, B)` (DiRT Rally's terrain). So a mask goes with either place,
  and so do the vertex's weights. Written as one `FVFData` block of three sets (`rbr_btb_writer::mesh::XMesh::more`); the vertex's `uv1` and
  `specular` carry them (`Plan::layer_uv`). A mesh without the sets draws plain. Layer coordinates are shifted per tile by whole units that keep
  every layer's tiling (`f32` at kilometres).
- `ReRbrLayerRise=C2,C3,C4` (ReRBR's own; `scene::Layers::rise`, `stage::Layers::rise`, `mode.layer.z` 3, `layer_risen` in `shader.wgsl`): each layer
  lies over those before it where its height rises over its paint, `w = sat(lerp(-C, C+1, sat(2a - 1 + h)))`, in the same chain. The paint `a` is
  the weights above (the mask's G, B and A), the height `h` the detail's alpha, the second's times the first's; `C` is the layer's contrast.
  It is how Assetto Corsa Rally paints its meadows, rocks, verges and gravel roads.
- `ReRbrLayerBlend=S` (ReRBR's own, with `ReRbrLayerUv=1`; `scene::Layers::blend`, `stage::Layers::blend`, `mode.layer.zw`): DiRT Rally's road blend with
  `DetailBlendScale` `S`. The second and third details carry their blend (height) maps in the alpha, read at the layer's own uv, and the weights R and G
  become `a = sat(1-R)`, `t = sat((h2-a)/(sat(a+S)-a))`, `R' = t²(3-2t)` and `G' = h3*G`, then the same chain. A material without the key is drawn as before.
- `ReRbrGrass=1` (ReRBR's own, a material section) and `settings.ini` `[ReRbrGrass]` (own section; `scene::Material::grass`,
  `track::GrassFx`): a converted stage's Assetto Corsa `[GRASS_FX]`: Dense grass grows on the marked materials by the
  ground texel's luminance (`luminance=min,max`) from the atlas `texture` (its `grid`, `base` and `group<n>_piece<m>`
  pieces), in place of its choice by colour; keys in `notes/assetto.md`.
- In `settings.ini`, `whole_track=1` under `[ReRbrGrass]` lets grass grow on marked materials beyond the
  40 m driveline band. A track with this option and no marked materials grows no grass. Existing luminance,
  cover and occlusion masks still apply (`track::GrassFx`, `grass::add`).
- `[ReRbrGrass] cover=<file>` and `cover_rect=xmin,ymin,xmax,ymax` (ReRBR's own, 2026-11-24; `track::GrassFx::cover`,
  `stage::Cover`, `Field::grassy`): a cover map, an 8-bit greyscale PNG in `Textures.zip`, a byte a texel over the
  rectangle (the stage's x and y as the `.trk` has them, row 0 at `ymin`): 0 no grass, any other value grows grass as
  the marked materials would (the value is the class a converter gives, not read yet). Outside the rectangle none.
  Without both keys the field is unchanged (byte-identical). With a cover map the atlas's group pieces are the grass: card
  kind 4 (`grass_cards.wgsl`; `Piece::piece` 2 in `grass/made.rs`), drawn from the eye (no 12 to 25 m fade-in: the stage has
  no base grass to fill the near ground), in the atlas's own colours (`Field::look` gives a white hue, so the ground's hue
  and the green-blade brightness of the base cards, which turned Wales' green tufts olive, do not touch them) and at the
  atlas's sizes within 0.8 to 1.2 (`OWN_VARY` in `grass_made.wgsl`; a base card's `CELL_VARY` and patch tallness spread them
  seven-fold, 5 m bushes on Finland), still lit as the other converted cards (dark root, warm tip). Written by the DiRT Rally import (`notes/dirt-rally.md`, Grass).
- Open: `MultiplyAdd` terrain looks flat; the `CollisionModel=2` meshes are not drawn
  specially; the semantics of `LODOut` for large tiles (centre or box) is ours.

## Stages converted from Assetto Corsa Rally

ReRBR had an import of that game's stages and stage mods on 2026-12-29 and 30. It is gone (user decision 2026-12-30): a mod holds only its
road and ground and needs the installed game for the rest. The import and its note `notes/acr.md` are in the history, last at `867e1ce11`.

- A stage it made is whole in its folder (`ACR_*` in the player's `tracks/`) and needs neither the game nor the mod to drive. It holds
  the game's assets, so it stays with the player who converted it.
- `acr-conversion.json` marks one. The launcher labels and filters by it (`rbr-launcher/src/btb.rs`, `Import::AssettoCorsaRally`).
- They are the only stages with `ReRbrOneSided`, `ReRbrMeasured`, `ReRbrLayerRise` and `people.ini`. No converter here writes these, so
  only these stages show a fault in their readers.
- They are the heaviest BTB stages we have. Tossa Sud draws 288,000 mesh groups, and Tossa Nord's placements come to 968 million
  triangles, so nothing in a load may take room per placed triangle ([renderer.md](renderer.md), "Moments").
- Loading Camiers at `ultra`, 1920x1080 (Radeon Navi 44): 28.9 s and 7.2 GB before the flat mesh reader, 11.5 s and 3.7 GB with it and
  without our grass (`whole_track=1` and no marked material: the levels place their own). Tossa Sud's first frame: 77 to 32 s, roughly.

## Load phases (measured)

`RBR_LOAD_PHASES=1` (`rbr_btb::phases`, hooks in `Scene::load`, `stage/btb.rs`, the viewer's `scene.rs`, `renderer/build.rs`,
`screenshot.rs`) prints one line per phase to stderr: seconds, resident and peak memory. Measured with a viewer
screenshot, 1280x720, `--enhance all,grass-light`, file cache warm, median of 3, radv. Seconds; "stage build" is the
plans, collision, expanding, grouping, roads, textures and light; "GPU" the renderer's build outside the bakes.

| Stage | wall | parse (list, xform, .x) | stage build | grass + surfaces | bakes (occl, bounce, probes) | GPU (of it pipelines) | peak |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DR Finland route_0 (36k objects, 67k instances, 3.1M baked vertices) | 18.7 | 5.4 (4.2, 0.3, 1.0) | 1.9 | 2.8 | 6.1 (1.1, 2.0, 3.0) | 2.2 (0.5) | 2.46 GB |
| DR Greece route_0 (17k objects, 1.8M baked vertices) | 8.8 | 1.2 (0.6, 0.1, 0.5) | 0.9 | 1.0 | 3.2 (0.4, 0.8, 2.0) | 1.8 (0.5) | 1.61 GB |
| RSF Kaihuavaara 2022 (4.5k objects, 2.1M vertices) | 4.2 | 0.4 (0.06, 0.05, 0.3) | 0.5 | 0.4 | 1.5 (0.4, 0.5, 0.6) | 1.0 (0.4) | 1.02 GB |
| same, `RBR_BTB_INSTANCE=auto` (1.0M vertices, 69k placements) | 4.5 | 0.4 | 0.4 | 0.4 | 1.6 (0.5, 0.3, 0.8) | 1.1 (0.5) | 0.89 GB |
| AC Roure Beuil Downhill (4.8k objects, 3.5M vertices, all bumped) | 6.8 | 1.0 (0.08, 0.04, 0.9) | 1.0 | 0.7 | 1.8 (0.4, 0.6, 0.9) | 1.6 (0.7) | 2.22 GB |

- The `.x` reader leaves the numbers in the file's bytes and decodes an array of structs as one list (`xfile::Structs`), not a
  named value each: peak memory of `Scene::load` 0.95 to 0.30 GB on Gabiria, 2.4 to 0.8 on Spa's chevron stage, 6.1 to 1.3 on the
  converted Camiers, and two to three times faster on most stages; ten stages' meshes the same to the bit.
- Parsing the `.x` meshes took 0.6 to 1.1 GB of resident memory before that (the scene's meshes, dropped when the load returns); the
  expanded vertices (about 76 bytes each) and the grass field add 0.3 to 0.5 GB; the GPU buffers are 0.15 to 0.3 GB.
- `objectlist.ini` takes 4.2 s on Finland (5 MB, 67k sections) and 0.6 s on Greece: `Object::parse_all` finds each
  `[Object_i]` by a linear search of all sections (quadratic); the format is not the cost. Fixed (a map by name): Finland
  0.11 s, its plain screenshot run 8.5 to 4.4 s.
- Without `--enhance` Finland takes 10.4 s (no bakes, no grass). Pipeline creation takes 0.4 to 0.7 s with the driver's
  shader cache warm and 45 s on the first run of a new pipeline set (Finland with grass, Roure): no pipeline cache is kept.
- Sky occlusion reads the geometry and the driveline only; bounce reads the sun and the probes the sky, so they stay at
  load. The window draws the probes after its first frame.
- Preparing (`rbr-ac-tracks prepare`, the map 41 files): Finland 16.4 s, Greece 3.9 s, Kaihuavaara 2.0 s, Roure 2.1 s.
- Estimated, not built: a GPU-ready package (nothing parsed, expanded or grouped at load; occlusion, ground flags, grass
  ground list and roads stored) takes Finland to about 7 s, Greece 5, Kaihuavaara 2.4, Roure 3.6, with a peak near
  1.0, 0.8, 0.5 and 0.9 GB. A sidecar of those same extras beside BTB gives 13.8, 7.0, 3.4 and 5.3 s (Finland 9.7 s
  with `parse_all` made linear) and a peak 0.2 to 0.3 GB lower.

## The flat pad

- A generated BTB stage (`rbr_btb::pad`, `BUILD 1`): a level 2 km square of one material, written as an ordinary BTB
  track folder (`track/`) and prepared (`stage/`) under `<player>/pad/<name>-b<BUILD>/`, never listed by the launcher.
- Geometry: 100x100 squares of 20 m at height 0, UVs tiling every 10 m; start on the centreline 500 m in from one edge
  facing the far edge; driveline straight from 50 m behind the start to 1450 m ahead; pace notes start, splits at 400
  and 800 m, finish at 1300 m, end 50 m after.
- One pad per material: `pad-tarmac` 37, `pad-gravel` 17, `pad-snow` 101 (`SnowOnGravel_Shallow`, the tyre work's snow),
  `pad-<id>` any other id 1-255 (`pad-116` is NGP's ice, unnamed in 1.02's table); stage number `2_000_000 + id`; `mat.ini` one map, all cells the id, with
  `damp`/`wet` rows of id+1/id+2 for a `_Dry` id; `track.ini` physics `tarmac`/`snow`/`gravel` from the key prefix (gravel when unnamed).
- One `Visible=1`, `CollisionModel=0` ground object, so the mesh is both drawn (`BTB_Diffuse`, one generated grid
  texture) and in `col.col` (every face on `.mat` run 0); no `ksh` meshes, so the `(3,0x16)` chunk is empty.
- Preparation builds under a temporary sibling name (pid, call counter) and renames into place; an existing final
  directory is reused and never written in place, so eight parallel cold starts share one build.
- `rbr-standalone --stage pad-<name>` prepares the pad and runs as `--stage <prepared> --btb 41 --surface <pad's>`
  (explicit `--surface` wins); `viewer pad-<name>` prepares it and draws it as the BTB stage (the live command's
  `--stage pad-<name>` resolves in the physics program); `--manoeuvre` needs a pad stage.
