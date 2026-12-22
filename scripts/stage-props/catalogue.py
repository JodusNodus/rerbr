"""Publish the rendered library, a contact sheet and a portable source bundle."""

import json
import sys
import zipfile
from pathlib import Path

from curate import SETTING, curate
from people import CROWD, PEOPLE
from PIL import Image, ImageDraw, ImageFont


def catalogue(root):
    records = json.loads((root / "props-index.json").read_text())["models"]
    counts = json.loads((root / "triangles.json").read_text())
    curate(root)
    rural = [
        r
        for r in records
        if r["id"].startswith("rerbr/farm_") or r["category"] == "people"
    ]
    if rural:
        contact_sheet(root, rural, counts, "Farmyards and people", "farm.jpg")
    regional = [r for r in records if r["id"].startswith("rerbr/be_")]
    if regional:
        contact_sheet(root, regional, counts, "Belgium · Road and rally", "belgium.jpg")
    boards = [r for r in records if r["category"] == "facility"]
    if boards:
        contact_sheet(root, boards, counts, "Playground wayfinding", "facility.jpg")
    cards = contact_sheet(root, records, counts, "Ardennes roadsides", "sheet.jpg")
    plants = [
        item
        for item in records
        if item["category"] == "vegetation" and not item["id"].startswith("rerbr/tree_")
    ]
    if plants:
        contact_sheet(root, plants, counts, "Grasses and wild plants", "vegetation.jpg")
    script = Path(__file__).resolve().parent
    example = (
        '<a href="example.jpg">Playground preview ↗</a>'
        if (root / "example.jpg").exists()
        else ""
    )
    if (root / "pasture.jpg").exists():
        example += '<a href="pasture.jpg">Pasture preview ↗</a>'
    strips = [
        r
        for r in plants
        if r["id"].startswith(("rerbr/sward_", "rerbr/scrub_", "rerbr/stand_"))
    ]
    if strips:
        contact_sheet(root, strips, counts, "Verge and woodland strips", "strips.jpg")
        example += '<a href="strips.jpg">Verge and woodland strips ↗</a>'
    trees = [r for r in records if r["id"].startswith("rerbr/tree_")]
    if trees:
        contact_sheet(root, trees, counts, "Ardennes woodland", "trees.jpg")
        example += '<a href="trees.jpg">Ardennes woodland ↗</a>'
        if (root / "crowns.jpg").exists():
            example += '<a href="crowns.jpg">Tree silhouettes ↗</a>'
    stands = [
        r for r in plants if r["id"].startswith(("rerbr/hedge_", "rerbr/spruce_"))
    ]
    if stands:
        contact_sheet(root, stands, counts, "Spruce and field hedges", "stands.jpg")
        example += '<a href="stands.jpg">Spruce and field hedges ↗</a>'
    html = (
        (script / "gallery.html")
        .read_text()
        .replace("<!-- cards -->", "\n".join(cards))
        .replace("<!-- example -->", example)
    )
    (root / "index.html").write_text(html)
    with zipfile.ZipFile(root / "stage-props.zip", "w", zipfile.ZIP_DEFLATED) as z:
        for path in [*script.glob("*.py"), script / "gallery.html"]:
            z.write(path, "scripts/stage-props/" + path.name)
        repo = script.parents[1]
        z.write(repo / "LICENSE", "LICENSE")
        z.write(repo / "scripts/crowd/pack.py", "scripts/crowd/pack.py")
        for name in [
            "CREDITS.md",
            "LICENSE",
            "clips_f.glb",
            "clips_m.glb",
            *[spec[0] + ".glb" for *_, spec in PEOPLE],
        ]:
            z.write(CROWD / name, (CROWD / name).relative_to(repo))
        z.write(repo / "notes/stage-props.md", "notes/stage-props.md")
        z.write(repo / "notes/playground.svg", "notes/playground.svg")
        for path in sorted(root.rglob("*")):
            if path.is_file() and path.suffix in (
                ".glb",
                ".json",
                ".html",
                ".jpg",
                ".png",
            ):
                z.write(path, path.relative_to(root))


def contact_sheet(root, records, counts, title, filename):
    sheet = Image.new("RGB", (1840, 172 + 412 * ((len(records) + 3) // 4)), "#122923")
    draw = ImageDraw.Draw(sheet)

    def label(x, y, s, size, col="white"):
        draw.text(
            (x, y),
            s,
            font=ImageFont.truetype("DejaVuSans-Bold.ttf", size),
            fill=col,
            anchor="lt",
        )

    label(32, 32, f"ReRBR   /   {title}", 52)
    label(
        35,
        106,
        f"STAGE PROPS     /     {len(records)} MODELS     /     WIDTH × DEPTH × HEIGHT IN METRES",
        19,
        "#ffb96a",
    )
    cards = []
    for i, r in enumerate(records):
        x, y = 30 + 446 * (i % 4), 156 + 412 * (i // 4)
        src = Path(r["path"]).with_suffix(".png")
        pic = Image.open(root / src).convert("RGB")
        pic.save(root / src.with_suffix(".jpg"), quality=92)
        sheet.paste(pic.resize((430, 307), Image.Resampling.LANCZOS), (x, y))
        draw.rectangle((x, y + 307, x + 429, y + 395), fill="#f8f6ef")
        label(x + 15, y + 323, r["name"], 23, "#152e26")
        dims = " × ".join(f"{v:.2f}" for v in r["size"])
        detail = f"{dims} m   ·   {counts[r['id']]} tris"
        label(x + 15, y + 360, detail, 17, "#485a50")
        setting = SETTING.get(r["id"], "General")
        cards.append(f"""<article data-group="{r["category"]}" data-setting="{setting}">
        <a href="{src}"><img width="700" height="500" src="{src.with_suffix(".jpg")}" alt="{r["name"]}"></a>
        <section><small>{setting} / {r["category"]}  /  {"solid" if r["collides"] else "scenery"}</small>
        <h2>{r["name"]}</h2><p>{detail}</p>
        <footer><button title="Copy model ID">{r["id"]}</button><a download href="{r["path"]}">GLB ↓</a></footer>
        </section></article>""")
    sheet.save(root / filename, quality=94)
    return cards


if __name__ == "__main__":
    catalogue(Path(sys.argv[1]))
