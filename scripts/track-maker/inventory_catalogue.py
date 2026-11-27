#!/usr/bin/env python3
"""Write catalogue.md from inventory.json (local data only). Run inventory_merge.py first.

    python3 -I scripts/track-maker/inventory_catalogue.py [INVENTORY_DIR]

Rows sorted by impact = (missing + wrong + 0.5 extra) x visibility weight of the type. Coverage and recommendation text per
type/subtype is kept in COVER below; the patterns and top-20 sections come from the inventory (keyword counts, a score of
non-ok objects by nearness, distinct spots 150 m apart).
"""
import json, re, sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path.home() / "rerbr-tracks/spa-chevron/inventory"
W = {"house": 5, "barn": 3, "tree": 2, "hedge": 1.5, "prop": 1, "vehicle": 1.2, "fence": 0.8, "wall": 2, "gate": 1, "terrain": 1, "ground": 0.8}
PH = "Poly Haven models"
SPECIES = "species set (assets/species: ash, beech, birch, oak, hawthorn, hazel, spruce; field/forest, full/half/bare; hedges)"
TREES = f"tree cards and models from fir/pine/tree_small_02/jacaranda (generated); {SPECIES} exists in the asset folder"
# (coverage, recommendation) by key, then by type
COVER = {
    "prop/pole": ("poles.rs from OSM power (generated, props-chevron poles-full.json); wrong types: render has thin pale wooden poles", "parametric generator: curved concrete pole, H-pole, pylon, wire sag; then edit only for position"),
    "terrain/bank": ("bank.rs paint and the DEM mesh (generated)", "generator fix (bank paint: leaf litter, dark fern, not smooth orange/green); edit only for rock faces"),
    "fence/wood_post_wire": ("grass/fence generator from OSM barriers (fences-chevron.json)", "parametric generator (post spacing, 3-strand wire) placed by edit along runs; OSM has only part"),
    "prop/sign": ("procedural signs in props.rs (round/triangle/chevron/marker)", "parametric generator: more plates (STOP, yield, direction, 7.5 t, campsite); then edit only"),
    "vehicle/car": ("none", "CC0 source to find (Poly Haven has none usable; Kenney car kit low-poly) or parametric car body; 3 colours"),
    "vehicle/tractor": ("none", "CC0 source to find (1 model enough)"),
    "vehicle/trailer": ("none", "CC0 source to find or parametric box on wheels"),
    "vehicle/van": ("none", "reuse car generator, taller body"),
    "gate/farm_metal": (f"{PH}: large_iron_gate (single)", "parametric generator (tube gate, 3-4 m) and edit only"),
    "prop/lamp": ("props.rs lamp, Poly Haven street_lamp_01/02", "edit only (type and position); one more lamp style"),
    "prop/wood_pile": ("props.rs logs", "edit only"),
    "prop/bales_wrapped": ("props.rs bales (round, wrapped colour)", "edit only"),
    "prop/bales_round": ("props.rs bales", "edit only"),
    "prop/bin": (f"{PH}: metal_trash_can, props.rs waste_basket", "edit only"),
    "prop/mailbox": ("props.rs post_box", "edit only"),
    "prop/bench": (f"{PH}: painted_wooden_bench, props.rs bench", "edit only"),
    "prop/flowerpot": ("none", "CC0 source to find (tiny; low priority)"),
    "prop/other": ("mixed", "edit only or low priority"),
    "ground/gravel_yard": ("yards.rs from OSM yards (generated; some render dark brown earth)", "generator fix (yard paint colour) and edit only"),
    "ground/pasture": ("ortho ground and grass cards", "edit only (remove hedge/fence where open)"),
    "ground/lawn": ("ortho ground", "edit only"),
    "ground/ploughed": ("ortho ground", "edit only"),
    "ground/garden_bed": ("ortho ground", "edit only"),
    "terrain/rock_face": (f"rock.rs, {PH}: rock_face_01, rock_moss_set_01", "edit only (place rock models on cuts)"),
    "terrain/driveway": ("sideroads.rs / yards.rs", "edit only"),
    "terrain/ditch": ("ditch.rs (generated)", "edit only"),
}
TYPE = {
    "house": ("buildings.rs: OSM footprints extruded, generated walls and roofs (352 buildings; pale mottled walls, uniform blue/grey roofs)", "parametric generator: gable house with stone/render/brick wall textures, slate roof, windows, chimney; per-building material from OSM tags and edits"),
    "barn": ("buildings.rs generated (same walls)", "parametric generator: barn/shed variants (stone, timber, metal sheet) sharing the house generator"),
    "tree": (TREES, "species generator: oak, ash, beech, spruce, poplar-less; place by edit where LiDAR has none; fix size/state by edit"),
    "hedge": ("shrubs.rs/treeset.rs hedge cards (generated, LiDAR + OSM); asset folder has hedge species sets", "generator fix (open grass vs hedge, height, colour, bank scrub) then edit only; species hedges for laurel/conifer"),
    "fence": ("fences from OSM barriers (partial)", "parametric generator and edit only"),
    "wall": ("OSM walls (buildings.rs, partial)", "parametric generator (stone wall texture, height, length) and edit only"),
    "gate": ("none/partial", "parametric generator"),
    "vehicle": ("none", "CC0 source to find"),
    "prop": ("mixed", "edit only"),
    "ground": ("ortho ground", "edit only"),
    "terrain": ("DEM and bank paint", "edit only"),
}
SPECIES_KEYS = {"tree/oak", "tree/ash", "tree/beech", "tree/birch", "tree/spruce"}


def main():
    inv = json.load(open(ROOT / "inventory.json"))["spots"]
    st = defaultdict(lambda: {"n": 0, "m": 0.0, "c": 0, "s": Counter(), "bad": set(), "spots": set()})
    for sp in inv:
        for o in sp["objects"]:
            k = f'{o["type"]}/{o.get("subtype", "")}'
            r = st[k]
            r["n"] += 1; r["m"] += float(o.get("length_m") or 0); r["c"] += int(o.get("count") or 1)
            r["s"][o["status"]] += 1; r["spots"].add(sp["route_m"])
            if o["status"] != "ok":
                r["bad"].add(sp["route_m"])
    rows = []
    for k, r in st.items():
        t = k.split("/")[0]
        impact = (r["s"]["missing"] + r["s"]["wrong"] + 0.5 * r["s"]["extra"]) * W.get(t, 1)
        cov, rec = COVER.get(k, TYPE.get(t, ("", "")))
        if k in SPECIES_KEYS:
            cov = TREES
            rec = "species generator (assets/species has it): swap the card/model by edit; spruce also dark conifer walls in woods"
        rows.append((impact, k, r, cov, rec))
    rows.sort(key=lambda x: -x[0])
    L = ["# Chevron video inventory: catalogue", "",
         f"{len(inv)} spots (273 every 50 m, 43 extra at 25 m in villages and farms), {sum(len(s['objects']) for s in inv)} objects; `inventory.json`. "
         "Positions are rough (est): from the video frame by eye. Statuses are by eye on `compare/dNNNNN.png` (video above, render below, TM_chevron 08:33 build, viewer from staging at 09:34, clouds heavy). "
         "Counts are objects listed (one per spot-side, a run of hedge or fence counts once with its metres), not individual trees.", "",
         "## Catalogue (sorted by impact = (missing + wrong + 0.5 extra) x type visibility weight)", "",
         "| # | type/subtype | listed | spots | metres | ok / missing / wrong / extra | existing assets | recommended way |", "|---|---|---|---|---|---|---|---|"]
    for i, (imp, k, r, cov, rec) in enumerate(rows, 1):
        s = r["s"]
        L.append(f'| {i} | {k} | {r["n"]} | {len(r["spots"])} | {r["m"]:.0f} | {s["ok"]} / {s["missing"]} / {s["wrong"]} / {s["extra"]} | {cov} | {rec} |')
    L += ["", "Where missing or wrong (route m) per row: `stats.json` (`bad`), local.", ""]
    # patterns
    n = len(inv)
    def spots_matching(rx, only_summary=False):
        c = 0
        for s in inv:
            t = s["render_summary"].lower() + ("" if only_summary else " " + " ".join(o["note"] for o in s["objects"]).lower())
            c += bool(re.search(rx, t))
        return c
    hedge_extra = sum(1 for s in inv if any(o["type"] == "hedge" and o["status"] in ("wrong", "extra") for o in s["objects"]))
    bank_wrong = sum(1 for s in inv if any(o["type"] == "terrain" and o["subtype"] == "bank" and o["status"] == "wrong" for o in s["objects"]))
    pole_bad = sum(1 for s in inv if any(o.get("subtype") == "pole" and o["status"] != "ok" for o in s["objects"]))
    house_bad = sum(1 for s in inv if any(o["type"] == "house" and o["status"] in ("wrong", "missing") for o in s["objects"]))
    house_any = sum(1 for s in inv if any(o["type"] == "house" for o in s["objects"]))
    fence_miss = sum(1 for s in inv if any(o["type"] == "fence" and o["status"] == "missing" for o in s["objects"]))
    veh = sum(1 for s in inv if any(o["type"] == "vehicle" and o["status"] == "missing" for o in s["objects"]))
    pale_hz = spots_matching(r"pale|blue|teal|cyan|haze|hazy")
    white = spots_matching(r"white (streak|gravel)|streak")
    inside = spots_matching(r"inside (a |the )?(trunk|hedge|terrain)")
    sig_miss = sum(1 for s in inv if any(o.get("subtype") == "sign" and o["status"] == "missing" for o in s["objects"]))
    pop = sum(1 for s in inv if any(o.get("subtype") == "poplar" and o["status"] in ("extra", "wrong") for o in s["objects"]))
    L += ["## Patterns (repeated across 20 or more spots: generator fixes, not hand edits)", "",
          "| pattern | spots | verdict | note |", "|---|---|---|---|",
          f"| Hedges where the video has open grass, a bank, a fence or a lower/other hedge (hedge objects wrong or extra) | {hedge_extra} of {n} | confirmed, the biggest | dark, spiky, 2-3 m walls on both sides; the camera sits inside one in about {inside} spots (10600, 11200, 12725-12950 worst). Fix: hedge placement from LiDAR is too eager; height cap and drop where the video shows scrub 1 m |",
          f"| Mid-distance woods and ridges pale, blue or teal (summaries mentioning pale, blue, haze) | {pale_hz} of {n} (keyword, loose) | confirmed | the far ridge reads as a pale teal band instead of dark wooded hills; spruce plantations pale blue. Fix: far/vista tint and in-scatter, conifer darkness (renderer or vista, not hand edits) |",
          f"| Utility poles missing, wrong type or wrong place | {pole_bad} of {n} | confirmed (new) | video has big curved concrete poles, H-poles, pylons and wires; render has thin pale wooden poles, some absent. Fix: pole generator types from OSM `power=pole` plus wire sag |",
          f"| Banks: smooth orange clay or bright green slope where the video has leaf-litter, fern, scrub or rock | {bank_wrong} of {n} | confirmed (new) | worst 7000-8800 (about 16) and 9000-10450; bank paint colour and texture, rock faces |",
          f"| Wire/post fences missing along pastures | {fence_miss} of {n} | confirmed (new) | video fences wood post and wire on most pasture edges; OSM has few. Fix: fence generator along pasture/field edges from the ortho (a candidate for a pass, then edit) |",
          f"| Houses wrong (pale mottled walls, wrong type, small) or missing, of spots with a house | {house_bad} of {house_any} | confirmed: too pale and wrong material; 'too far back' only in about 10 spots | generator fix: wall colour/material by type, and footprint placement where OSM sets buildings back |",
          f"| White streaks on the right verge at 12.75 km | {white} spots mention streaks (1500, 1950, 2050, 2850, 3350, 4350, 4700, 9425, 10250, 12750, 13250); only 12750 is in the 12.5-13 km area | rejected as a 12.75 km pattern; a recurring minor verge artefact (about 11 spots), it is white gravel/slab at the edge, not general | check by build, not by hand edit |",
          f"| Parked cars/vans/tractors/trailers absent | {veh} of {n} (34 cars, 9 tractors, 6 trailers, 3 vans) | confirmed; needs assets, no generator exists | villages and farms only |",
          f"| Signs missing (chevron, warning, STOP, direction, 7.5 t) | {sig_miss} of {n} | confirmed | props.rs has the plates; add the plates and place by edit, or from OSM `traffic_sign` |",
          f"| Thin poplars (columnar) standing for broad oaks, ash and beech | {pop} spots with poplar extra/wrong, plus 'thin poplar-like' notes in about 90 spots by keyword | confirmed | LiDAR crowns are used with the wrong model; the card model choice (columnar) at large crowns; solved by species generator |",
          "", "Not repeated enough for a generator fix: gravel yards dark brown (7 wrong, 15 missing), orange-brown bare earth strips (about 10), camera inside terrain at 12800.", ""]
    # top 20
    sc = []
    for s in inv:
        v = 0
        for o in s["objects"]:
            if o["status"] == "ok":
                continue
            w = W.get(o["type"], 1) * (1.5 if o["status"] in ("missing", "wrong") else 0.7)
            w *= 1 / (1 + o["ahead_m"] / 60) * (1.4 if o["lateral_m"] < 12 else 0.8)
            if o["type"] in ("hedge", "fence", "wall"):
                w *= min(2, 1 + (o.get("length_m") or 0) / 60)
            v += w
        sc.append((v, s["route_m"], s))
    sc.sort(key=lambda x: -x[0])
    sel = []
    for v, m, s in sc:
        if all(abs(m - x[1]) >= 150 for x in sel):
            sel.append((v, m, s))
        if len(sel) == 20:
            break
    L += ["## Top 20 spots (score = non-ok objects by type weight and nearness; 150 m apart)", "",
          "| route m | stage d | setting | to do |", "|---|---|---|---|"]
    for v, m, s in sel:
        bad = [f'{o["type"]}/{o.get("subtype", "")} {o["side"]} {o["status"]}' for o in s["objects"] if o["status"] != "ok" and o["type"] in ("house", "barn", "tree", "vehicle", "wall", "gate", "fence")][:6]
        L.append(f'| {m} | {m - 50} | {s["setting"]} | {"; ".join(bad)}. {s["render_summary"][:140]} |')
    (ROOT / "catalogue.md").write_text("\n".join(L) + "\n")
    print("\n".join(L[:30]))


if __name__ == "__main__":
    main()
