#!/usr/bin/env python3
"""Merge the per-chunk inventory parts into inventory.json and print statistics (local data only).

    python3 -I scripts/track-maker/inventory_merge.py [INVENTORY_DIR]

Reads part-N.json (spots with route_m, objects: ahead_m, lateral_m, side ...), adds stage_d (s - 50), video_t (alignment.json),
frame (frames50/sNNNNN.jpg when it exists, else the ffmpeg-extracted compare frame), render (the compare sheet) and each
object's e, n (inventory_tools.locate, pos "est"). Writes inventory.json {version: 1, spots: [...]} and stats.json.
"""
import glob, json, sys
from collections import Counter, defaultdict
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import inventory_tools as T

ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path.home() / "rerbr-tracks/spa-chevron/inventory"
REF = Path.home() / "rerbr-tracks/spa-chevron/reference"


def video_t(m, s):
    for (t0, s0), (t1, s1) in zip(m, m[1:]):
        if s0 <= s <= s1 and s1 > s0:
            return round(t0 + (t1 - t0) * (s - s0) / (s1 - s0), 2)
    return None


def main():
    D, o = T.driveline(), T.origin()
    m = json.load(open(REF / "alignment.json"))["map"]
    spots = []
    for f in sorted(glob.glob(str(ROOT / "part-*.json"))):
        spots += json.load(open(f))["spots"]
    spots.sort(key=lambda s: s["route_m"])
    for sp in spots:
        s = sp["route_m"]
        sp["stage_d"] = s - 50
        sp["video_t"] = video_t(m, s)
        f50 = REF / "frames50" / f"s{s:05d}.jpg"
        sp["frame"] = str(f50 if f50.exists() else ROOT / "compare/work" / f"v{s:05d}.jpg")
        sp["render"] = str(ROOT / "compare" / f"d{s:05d}.png")
        for ob in sp["objects"]:
            lat = float(ob.get("lateral_m", 0))
            sign = -1 if ob["side"] == "left" else 1
            ob["e"], ob["n"] = T.locate(D, o, s, float(ob.get("ahead_m", 0)), lat * (sign if ob["side"] != "ahead" else 1))
            ob["pos"] = "est"
    json.dump({"version": 1, "spots": spots}, open(ROOT / "inventory.json", "w"), indent=1)
    st = defaultdict(lambda: {"n": 0, "metres": 0.0, "count": 0, "status": Counter(), "spots": set(), "bad": []})
    for sp in spots:
        for ob in sp["objects"]:
            k = f'{ob["type"]}/{ob.get("subtype", "")}'
            r = st[k]
            r["n"] += 1
            r["metres"] += float(ob.get("length_m") or 0)
            r["count"] += int(ob.get("count") or 1)
            r["status"][ob["status"]] += 1
            r["spots"].add(sp["route_m"])
            if ob["status"] != "ok":
                r["bad"].append(sp["route_m"])
    out = {k: {"n": r["n"], "metres": r["metres"], "count": r["count"], "status": dict(r["status"]), "spots": len(r["spots"]),
               "bad": sorted(set(r["bad"]))} for k, r in st.items()}
    json.dump(out, open(ROOT / "stats.json", "w"), indent=1)
    print(len(spots), "spots", sum(len(s["objects"]) for s in spots), "objects")
    for k, r in sorted(out.items(), key=lambda kv: -kv[1]["n"]):
        print(f'{k:42} n={r["n"]:4} spots={r["spots"]:3} m={r["metres"]:6.0f} ' + " ".join(f"{a}={b}" for a, b in r["status"].items()))


if __name__ == "__main__":
    main()
