"""Lift a tree-set manifest's grades: lift-tree-set.py IN.json OUT.json ROLE=FACTOR ... [shade=VALUE]
Every `grade` of the role's entries is multiplied by FACTOR (the three channels alike: brighter, not more saturated);
`shade=` sets the manifest's shade gain. Roles not named are copied unchanged."""
import json, sys
src, dst, *args = sys.argv[1:]
d = json.load(open(src))
for a in args:
    k, v = a.split("=")
    if k == "shade":
        d["shade"] = float(v)
        continue
    for e in d[k]:
        if "grade" in e:
            e["grade"] = [round(c * float(v), 4) for c in e["grade"]]
json.dump(d, open(dst, "w"), indent=1)
