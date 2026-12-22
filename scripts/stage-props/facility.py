"""Small signed zones. Three boards share one 512 px texture per group."""
from functools import lru_cache
import io
from pathlib import Path
import subprocess

import numpy as np
from PIL import Image, ImageDraw, ImageFont

import belgium
from mesh import Model, tile
from weather import age

# ID, face legend and either a zone number or a direction/warning.
BOARDS = [
    ("service", "SERVICE AREA", "01"),
    ("brake", "BRAKING TEST", "02"),
    ("gravel", "GRAVEL TEST", "03"),
    ("jump", "JUMP LINE", "04"),
    ("rough", "ROUGH ROAD", "05"),
    ("quarry", "QUARRY LOOP", "06"),
    ("drift", "DRIFT PARK", "07"),
    ("sealed", "SKIDPAD", "08"),
    ("loose", "LOOSE SKIDPAD", "09"),
    ("ahead", "JUMP LINE", "↑"),
    ("right", "ROUGH ROAD", "→"),
    ("left", "DRIFT PARK", "←"),
    ("crest", "JUMP AHEAD", "!"),
    ("cross", "CROSSING", "+"),
    ("entry", "PLAYGROUND", "R"),
]
MODELS = [
    ("park_" + key, text.title() + (" " + icon if icon in "↑←→" else ""), "facility", i)
    for i, (key, text, icon) in enumerate(BOARDS)
] + [("park_map", "Playground site map", "facility", len(BOARDS))]

PAPER = "#efe9d4"
GREEN = "#203d36"
AMBER = "#dca749"


def label(draw, centre, text, size, width, colour=PAPER):
    while True:
        font = ImageFont.truetype("DejaVuSans-Bold.ttf", size)
        if font.getlength(text) <= width:
            break
        size -= 1
    draw.text(centre, text, fill=colour, font=font, anchor="mm")


def face(key, text, icon):
    panel = Image.new("RGB", (512, 144), GREEN)
    d = ImageDraw.Draw(panel)
    warning = icon in "!+"
    accent = AMBER if warning or icon.isdigit() else PAPER
    d.rounded_rectangle((7, 7, 504, 136), 8, outline=PAPER, width=3)
    if warning:
        d.polygon([(66, 20), (18, 115), (114, 115)], accent)
        label(d, (66, 81), icon, 55, 55, GREEN)
    elif icon in "↑←→":
        arrow = Image.new("RGBA", (90, 90))
        ImageDraw.Draw(arrow).polygon(
            [(44, 4), (86, 45), (73, 58), (53, 38), (53, 86), (35, 86),
             (35, 38), (15, 58), (2, 45)], PAPER
        )
        arrow = arrow.rotate({"↑": 0, "←": 90, "→": -90}[icon])
        panel.paste(arrow, (19, 26), arrow)
    else:
        d.rounded_rectangle((20, 20, 110, 123), 4, fill=accent)
        label(d, (65, 70), icon, 59, 82, GREEN)
    label(d, (305, 66), text, 60, 357)
    d.line((131, 109, 480, 109), fill=accent, width=3)
    if key == "entry":
        d.rectangle((224, 96, 386, 124), fill=GREEN)
        label(d, (306, 109), "rerbr", 26, 160)
    for x in (14, 497):
        d.ellipse((x-3, 69, x+3, 75), "#939b92")
    return age(panel, "panel", key)


def site_map():
    """Render the driving paths directly from the generator's SVG."""
    plan = (Path(__file__).resolve().parents[2] / "notes/playground.svg").read_text()
    defs = plan[plan.index("<defs>"):plan.index("</defs>")+7]
    layers = ""
    for ids, colour in [("west slide switch cross links turns start home", GREEN),
                        ("east loose wood lanes gravel-strip", "#a26739")]:
        layers += "".join(f'<use xlink:href="#{key}" stroke="{colour}"/>' for key in ids.split())
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
    viewBox="-20 -10 1040 660" width="1024" height="650">{defs}
    <rect x="-20" y="-10" width="1040" height="660" fill="{PAPER}"/>
    <g fill="none" stroke-width="14" stroke-linecap="round">{layers}</g>
    <circle cx="140" cy="130" r="56" fill="#a26739"/><circle cx="140" cy="340" r="56" fill="{GREEN}"/>
    <circle cx="875" cy="603" r="19" fill="#b73323" stroke="white" stroke-width="5"/></svg>'''
    png = subprocess.check_output(["rsvg-convert"], input=svg.encode())
    img = Image.new("RGB", (512, 432), GREEN)
    img.paste(Image.open(io.BytesIO(png)).resize((494, 314), Image.Resampling.LANCZOS), (9, 60))
    d = ImageDraw.Draw(img)
    label(d, (256, 28), "PLAYGROUND   /   rerbr", 31, 470)
    for i, (x, y) in enumerate([(834, 530), (519, 603), (740, 559), (384, 461),
                                (529, 516), (801, 134), (413, 230), (140, 340), (140, 130)]):
        p, q = 19 + x * 0.475, 65 + y * 0.475
        d.ellipse((p-13, q-13, p+13, q+13), AMBER)
        label(d, (p, q), str(i+1), 18, 22, GREEN)
    label(d, (256, 402), "TARMAC   /   GRAVEL     •     START IN RED", 19, 475)
    return age(img, "panel", "map")


@lru_cache(None)
def page(group):
    atlas = Image.new("RGB", (512, 512), GREEN)
    if group * 3 >= len(BOARDS):
        atlas.paste(site_map())
    else:
        for i, spec in enumerate(BOARDS[group*3:group*3+3]):
            atlas.paste(face(*spec), (0, i*144))
    for i, key in enumerate(("zinc", "iron")):
        atlas.paste(age(tile(key), key, "park").resize((256, 80)), (i*256, 432))
    return atlas


def export(path, index):
    m = Model()
    wide = index == len(BOARDS)
    w, h, z = (1.45, 2.45, 0.56) if wide else (1.27, 0.71, 0.99)
    for x in (-w*0.68, w*0.68):
        m.tube((x, 0, 0), (x, 0, z+h-0.09), 0.037, "zinc", 8)
    for level in (z + 0.12, z + h - 0.12):
        m.box((0, -0.048, level), (w*1.86, 0.033, 0.046), "iron")
    belgium.board(m, [(-w,z), (w,z), (w,z+h), (-w,z+h)], -0.095, "panel")
    for j, (points, key, uv) in enumerate(m.faces):
        if key == "panel":
            start = 0 if wide else index % 3 * 144
            rect = (3, start + 3, 506, 426 if wide else 138)
        else:
            rect = (5 if key == "zinc" else 261, 437, 246, 70)
        coords = (np.array(uv) * rect[2:] + rect[:2]) / 512
        m.faces[j] = points, key, coords
    return m.save(path, page((len(BOARDS) + 2) // 3 if wide else index // 3), opaque=True)
