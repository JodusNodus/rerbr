"""Draws the labels of `rbr-track-maker labels` over a compare sheet's render.

    python3 -I scripts/track-maker/label-sheet.py RENDER.png LABELS.json OUT.png

LABELS.json has the pixel shapes (segments and a label point each), the generated trees as dots and the camera's s and route
metre. Buildings are yellow outlines named by OSM way (`osm N`), `lidar N` for the LiDAR-only ones and `added N` for the edits'
own; the edits' entries are coloured by kind with their `list[index]`; trees are dots tagged by kind letter and height
(c conifer, b broadleaf, s shrub). A shape the LiDAR surface hides from the camera is drawn dim and dashed-looking (half alpha).
The picture is cut at row 648 like the sheets (the video's banner sits below).
"""
import json, sys

from PIL import Image, ImageDraw, ImageFont

CROP = 648
COLOURS = {
    "building": (255, 215, 0), "building_edit": (255, 140, 0), "building_add": (255, 80, 200), "tree_edit": (80, 220, 255),
    "tree_add": (60, 255, 120), "hedge": (120, 255, 60), "patch": (255, 255, 255), "fence": (255, 120, 120),
    "wall": (200, 160, 255), "prop": (255, 60, 60), "remove": (160, 160, 160),
}
TREES = {"conifer": (30, 200, 90), "broadleaf": (230, 230, 60), "shrub": (110, 190, 255)}


def main(render, labels, out):
    doc = json.load(open(labels))
    img = Image.open(render).convert("RGBA").crop((0, 0, 1280, CROP))
    over = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(over)
    try:
        font = ImageFont.load_default(size=13)
    except TypeError:
        font = ImageFont.load_default()
    for t in doc["trees"]:
        x, y = t["pixel"]
        a = 90 if t["hidden"] else 255
        c = TREES.get(t["kind"], (255, 255, 255))
        d.ellipse((x - 3, y - 3, x + 3, y + 3), fill=c + (a,))
        d.text((x + 5, y - 6), t["label"], fill=c + (a,), font=font)
    for s in doc["shapes"]:
        c = COLOURS.get(s["kind"], (255, 255, 255))
        for x0, y0, x1, y1, hidden in s["segments"]:
            d.line((x0, y0, x1, y1), fill=c + (90 if hidden else 255,), width=2)
        at = s.get("at")
        if at:
            x, y = at["pixel"]
            a = 110 if at["hidden"] else 255
            w = d.textlength(s["label"], font=font)
            d.rectangle((x - 2, y - 2, x + w + 2, y + 14), fill=(0, 0, 0, 150 if a == 255 else 70))
            d.text((x, y - 1), s["label"], fill=c + (a,), font=font)
    img = Image.alpha_composite(img, over).convert("RGB")
    d = ImageDraw.Draw(img)
    head = f"labels  s {doc['s']:.0f}" + (f"  (route {doc['route_m']:.0f})" if doc.get("route_m") else "")
    d.rectangle((0, 0, 9 * len(head) + 12, 20), fill=(0, 0, 0))
    d.text((6, 4), head, fill=(255, 255, 255), font=font)
    img.save(out)


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    main(*sys.argv[1:])
