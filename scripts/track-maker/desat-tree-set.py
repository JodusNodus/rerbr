"""Take colour out of a tree-set manifest: desat-tree-set.py IN.json OUT.json ROLE=SAT_FACTOR[:GRADE_KEEP] ... [asset_dir=ABS]
Every `sat` (the share of its own colour a texel keeps, see `treeset::desaturated`) of the role's entries is multiplied by
SAT_FACTOR (an entry with no `sat` keeps the default). With GRADE_KEEP every `grade` is pulled toward its own luminance
(Rec.709 weights), keeping that share of its colour: the hue stays, the luminance stays, the chroma falls.
Roles not named are copied unchanged. `asset_dir=` sets the manifest's asset folder (the copy lives elsewhere, and the
folder is relative to the manifest)."""
import json, sys
src, dst, *args = sys.argv[1:]
d = json.load(open(src))
for a in args:
    k, v = a.split("=")
    if k == "asset_dir":
        d[k] = v
        continue
    sat, _, keep = v.partition(":")
    for e in d[k]:
        if "sat" in e:
            e["sat"] = round(e["sat"] * float(sat), 4)
        if keep and "grade" in e:
            r, g, b = e["grade"]
            l = 0.2126 * r + 0.7152 * g + 0.0722 * b
            e["grade"] = [round(l + (c - l) * float(keep), 4) for c in (r, g, b)]
json.dump(d, open(dst, "w"), indent=1)
