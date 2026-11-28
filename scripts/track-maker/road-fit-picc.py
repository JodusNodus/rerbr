#!/usr/bin/env python3
"""Compare road-fit.csv edge columns with PICC's surveyed VOB road boundaries."""

import argparse
import csv
import json
import math
from pathlib import Path


CELL = 20.0
REACH = 9.0
COS_30 = math.cos(math.radians(30.0))


def road_segments(stage_dir):
    features = json.loads((stage_dir / "sources/picc/layer-20.json").read_text())["features"]
    segments = []
    for feature in features:
        attrs = feature["attributes"]
        if attrs.get("NATUR_CODE") != "VOB" or attrs.get("TYPE_CODE") == "BVT":
            continue
        for path in feature["geometry"].get("paths", []):
            segments.extend(zip(path, path[1:]))
    return segments


def segment_grid(segments):
    grid = {}
    for index, (start, end) in enumerate(segments):
        min_x = math.floor(min(start[0], end[0]) / CELL)
        max_x = math.floor(max(start[0], end[0]) / CELL)
        min_y = math.floor(min(start[1], end[1]) / CELL)
        max_y = math.floor(max(start[1], end[1]) / CELL)
        for cell_x in range(min_x, max_x + 1):
            for cell_y in range(min_y, max_y + 1):
                grid.setdefault((cell_x, cell_y), []).append(index)
    return grid


def crossings(row, segments, grid):
    x, y, tangent_x, tangent_y = (float(row[key]) for key in ("x", "y", "tx", "ty"))
    length = math.hypot(tangent_x, tangent_y) or 1.0
    direction_x, direction_y = tangent_x / length, tangent_y / length
    normal_x, normal_y = -direction_y, direction_x
    cells = set()
    for cell_x in range(math.floor((x - REACH) / CELL), math.floor((x + REACH) / CELL) + 1):
        for cell_y in range(math.floor((y - REACH) / CELL), math.floor((y + REACH) / CELL) + 1):
            cells.update(grid.get((cell_x, cell_y), ()))

    offsets = []
    for index in cells:
        (start_x, start_y), (end_x, end_y) = segments[index]
        segment_x, segment_y = end_x - start_x, end_y - start_y
        segment_length = math.hypot(segment_x, segment_y)
        if segment_length < 1e-9:
            continue
        alignment = abs((segment_x * direction_x + segment_y * direction_y) / segment_length)
        if alignment < COS_30:
            continue
        denominator = normal_x * segment_y - normal_y * segment_x
        if abs(denominator) < 1e-9:
            continue
        relative_x, relative_y = start_x - x, start_y - y
        offset = (relative_x * segment_y - relative_y * segment_x) / denominator
        along = (relative_x * normal_y - relative_y * normal_x) / denominator
        if 0.0 <= along <= 1.0 and abs(offset) <= REACH:
            offsets.append(offset)
    offsets.sort()
    distinct = []
    for offset in offsets:
        if not distinct or abs(offset - distinct[-1]) >= 0.15:
            distinct.append(offset)
    return distinct


def quantile(values, fraction):
    values = sorted(values)
    return values[round((len(values) - 1) * fraction)] if values else float("nan")


def compare(rows, segments, grid, prefix):
    errors = []
    width_biases = []
    outliers = []
    eligible = 0
    too_far = 0
    for row in rows:
        hits = crossings(row, segments, grid)
        if not hits:
            continue
        low = float(row[f"{prefix}_lo"])
        high = float(row[f"{prefix}_hi"])
        middle = (low + high) / 2.0
        right_edges = [edge for edge in hits if edge < middle]
        left_edges = [edge for edge in hits if edge > middle]
        if not right_edges or not left_edges:
            continue
        eligible += 1
        surveyed_low = min(right_edges, key=lambda edge: abs(edge - low))
        surveyed_high = min(left_edges, key=lambda edge: abs(edge - high))
        low_error, high_error = abs(low - surveyed_low), abs(high - surveyed_high)
        if max(low_error, high_error) > 2.5:
            too_far += 1
            outliers.append(
                (
                    max(low_error, high_error),
                    float(row["route"]),
                    low_error,
                    high_error,
                    low,
                    high,
                    surveyed_low,
                    surveyed_high,
                )
            )
            continue
        errors.extend((low_error, high_error))
        width_biases.append((high - low) - (surveyed_high - surveyed_low))

    print(
        f"{prefix}: {eligible} stations with both PICC sides; "
        f"{too_far} stations have an edge over 2.5 m away; "
        f"edge error p50/p75/p90 "
        f"{quantile(errors, 0.50):.2f}/{quantile(errors, 0.75):.2f}/{quantile(errors, 0.90):.2f} m; "
        f"width bias p50 {quantile(width_biases, 0.50):+.2f} m"
    )
    for _, route, low_error, high_error, low, high, surveyed_low, surveyed_high in sorted(outliers, reverse=True)[:8]:
        print(
            f"  route {route:.0f} m: fit {low:.1f}..{high:.1f}, "
            f"PICC {surveyed_low:.1f}..{surveyed_high:.1f}, "
            f"edge errors {low_error:.1f}/{high_error:.1f} m"
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage_dir", type=Path)
    parser.add_argument("csv", type=Path)
    parser.add_argument("prefixes", nargs="*", default=["ext_cur", "ext_new"])
    args = parser.parse_args()
    rows = list(csv.DictReader(args.csv.open()))
    segments = road_segments(args.stage_dir)
    grid = segment_grid(segments)
    print(f"PICC VOB: {len(segments)} boundary segments")
    for prefix in args.prefixes:
        compare(rows, segments, grid, prefix)


if __name__ == "__main__":
    main()
