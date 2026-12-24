#!/usr/bin/env python3
"""Packs Blender's crew .glb (`crew.py`) into the shipped ones (`crates/rbr-render/assets/crew/`), as the crowd's
figures are (`scripts/crowd/pack.py`: weights as bytes, UVs as shorts, attributes the renderer does not read dropped).

    pack.py IN_DIR OUT_DIR
"""
import os, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crowd"))
import pack  # noqa: E402

COPYRIGHT = ("Microsoft Rocketbox avatars and animation (MIT), Copyright (c) 2020 Microsoft; the gloves' hands from "
             "Blender Studio's Human Base Meshes (CC0); race suits, sleeves, collars, gloves, balaclavas, helmets, intercom "
             "booms, HANS, harnesses, the pacenote book and the seated poses by the ReRBR authors")

src, dst = sys.argv[1], sys.argv[2]
os.makedirs(dst, exist_ok=True)
total = 0
for role in ("driver", "codriver"):
    size = pack.figure(os.path.join(src, f"{role}.glb"), os.path.join(dst, f"{role}.glb"), COPYRIGHT)
    total += size
    print(f"{role}.glb: {size / 1e3:.0f} kB")
print(f"total: {total / 1e6:.2f} MB")
