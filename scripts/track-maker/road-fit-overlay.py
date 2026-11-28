#!/usr/bin/env python3
"""Overlay current and joint fitted road edges over the orthophoto and PICC survey."""

import argparse
import csv
import json
import math
from pathlib import Path

from PIL import Image, ImageDraw


def read_survey(stage_dir):
    path = stage_dir / "sources/picc/layer-20.json"
    features = json.loads(path.read_text())["features"]
    segments = []
    for feature in features:
        attributes = feature["attributes"]
        if attributes.get("NATUR_CODE") != "VOB" or attributes.get("TYPE_CODE") == "BVT":
            continue
        for road_path in feature["geometry"].get("paths", []):
            segments.extend(zip(road_path, road_path[1:]))
    return segments


def read_tiles(ortho_dir):
    tiles = []
    for path in ortho_dir.glob("*.png"):
        try:
            east, north, side = (float(value) for value in path.stem.split("_"))
        except ValueError:
            continue
        tiles.append((east, north, side, path))
    return tiles


def draw_scene(rows, survey, tiles, station, half, scale, title, candidate):
    centre = min(rows, key=lambda row: abs(float(row["route"]) - station))
    centre_x, centre_y = float(centre["x"]), float(centre["y"])
    size = round(2 * half * scale)
    image = Image.new("RGB", (size, size), (40, 40, 40))
    for east, north, side, path in tiles:
        if east > centre_x + half or east + side < centre_x - half or north > centre_y + half or north + side < centre_y - half:
            continue
        tile = Image.open(path).convert("RGB")
        metres_per_pixel = side / tile.width
        width = round(tile.width * metres_per_pixel * scale)
        height = round(tile.height * metres_per_pixel * scale)
        tile = tile.resize((width, height), Image.Resampling.BILINEAR)
        image.paste(
            tile,
            (
                round((east - (centre_x - half)) * scale),
                round(((centre_y + half) - (north + side)) * scale),
            ),
        )

    draw = ImageDraw.Draw(image)

    def pixel(east, north):
        return ((east - (centre_x - half)) * scale, ((centre_y + half) - north) * scale)

    bounds = (centre_x - half, centre_y - half, centre_x + half, centre_y + half)
    for (a, b) in survey:
        if max(a[0], b[0]) < bounds[0] or min(a[0], b[0]) > bounds[2] or max(a[1], b[1]) < bounds[1] or min(a[1], b[1]) > bounds[3]:
            continue
        draw.line([pixel(*a), pixel(*b)], fill=(235, 70, 235), width=2)

    def edge_path(low_key, high_key, low_colour, high_colour):
        paths = [[], []]
        previous = None
        for row in rows:
            if abs(float(row["route"]) - station) > half:
                continue
            route = float(row["route"])
            if previous is not None and route - previous > 3.5:
                for points, colour in zip(paths, (low_colour, high_colour)):
                    if len(points) > 1:
                        draw.line(points, fill=colour, width=3)
                paths = [[], []]
            previous = route
            east, north = float(row["x"]), float(row["y"])
            tx, ty = float(row["tx"]), float(row["ty"])
            tangent_length = math.hypot(tx, ty) or 1.0
            nx, ny = -ty / tangent_length, tx / tangent_length
            for points, key in zip(paths, (low_key, high_key)):
                value = row[key]
                if not value:
                    continue
                offset = float(value)
                points.append(pixel(east + nx * offset, north + ny * offset))
        for points, colour in zip(paths, (low_colour, high_colour)):
            if len(points) > 1:
                draw.line(points, fill=colour, width=3)

    if candidate:
        edge_path("ext_new_lo", "ext_new_hi", (75, 255, 75), (255, 220, 50))
    else:
        edge_path("ext_cur_lo", "ext_cur_hi", (255, 55, 55), (70, 140, 255))

    osm_points = []
    for row in rows:
        if abs(float(row["route"]) - station) > half or not row["osm"]:
            continue
        east, north = float(row["x"]), float(row["y"])
        tx, ty = float(row["tx"]), float(row["ty"])
        tangent_length = math.hypot(tx, ty) or 1.0
        offset = float(row["osm"])
        osm_points.append(pixel(east - ty / tangent_length * offset, north + tx / tangent_length * offset))
    if len(osm_points) > 1:
        draw.line(osm_points, fill=(0, 235, 255), width=2)

    draw.rectangle((0, 0, size, 42), fill=(0, 0, 0))
    draw.text((8, 5), title, fill=(255, 255, 255))
    legend_y = 25
    edge_colours = ((75, 255, 75), (255, 220, 50)) if candidate else ((255, 55, 55), (70, 140, 255))
    for x, colour, label in (
        (8, edge_colours[0], "right edge"),
        (104, edge_colours[1], "left edge"),
        (204, (235, 70, 235), "PICC"),
        (270, (0, 235, 255), "OSM"),
    ):
        draw.line((x, legend_y + 5, x + 16, legend_y + 5), fill=colour, width=3)
        draw.text((x + 21, legend_y), label, fill=(255, 255, 255))
    return image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage_dir", type=Path)
    parser.add_argument("csv", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("stations", nargs="+", type=float, help="route metres")
    parser.add_argument("--half", type=float, default=40.0)
    parser.add_argument("--scale", type=float, default=6.0)
    parser.add_argument("--ortho", type=Path)
    args = parser.parse_args()

    rows = sorted(csv.DictReader(args.csv.open()), key=lambda row: float(row["route"]))
    stage = json.loads((args.stage_dir / "stage.json").read_text())
    cache = args.stage_dir / stage.get("cache", "cache")
    ortho_dir = args.ortho or cache / "ortho/0.5"
    tiles = read_tiles(ortho_dir)
    survey = read_survey(args.stage_dir)
    panel_size = round(2 * args.half * args.scale)
    sheet = Image.new("RGB", (2 * panel_size, len(args.stations) * panel_size), (20, 20, 20))
    draw = ImageDraw.Draw(sheet)
    for index, station in enumerate(args.stations):
        y = index * panel_size
        for column, title in enumerate((f"Current edges  |  route {station:.0f} m", f"Candidate edges  |  route {station:.0f} m")):
            scene = draw_scene(rows, survey, tiles, station, args.half, args.scale, title, column == 1)
            sheet.paste(scene, (column * panel_size, y))
        draw.line((panel_size, y, panel_size, y + panel_size), fill=(255, 255, 255), width=2)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(args.out)
    print(f"PICC VOB: {len(survey)} segments; orthophoto tiles: {len(tiles)}")
    print(args.out)


if __name__ == "__main__":
    main()
