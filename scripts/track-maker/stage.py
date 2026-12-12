#!/usr/bin/env python3
"""Reads a track-maker stage folder's stage.json (see stage.example.json): the one source of the build's flag list.

  stage.py STAGE_DIR flags [--piece FROM TO] [--no-edits] [--full-stage DIR]   NUL-separated `build` flags
  stage.py STAGE_DIR get KEY      name, title, route, from, to, margin, cache, lidar, picc, video, alignment: one line, paths absolute

Paths in stage.json are relative to STAGE_DIR; an optional input whose file is missing is left out (a note on stderr).
Asset folders come from the environment: RBR_POLYHAVEN (default ~/rerbr-tracks/assets/polyhaven; tree models, ground
detail and the road texture's folder) and RBR_WOODS_DETAIL (default ~/rerbr-tracks/assets/polyhaven-ground-look),
RBR_SURF_GROUND (default ~/rerbr-tracks/assets/surf-ground), RBR_SURF_WOODS (default ~/rerbr-tracks/assets/surf-woods-2) and
RBR_GROUND_CLASS (default ~/rerbr-tracks/assets/ground-class). A stage's own folders go in stage.json `packs` (keys polyhaven,
woods_detail, surf_ground, surf_woods, ground_class; relative to STAGE_DIR, `~` expanded); the environment still wins.
"""
import json, os, sys

HOME = os.path.expanduser("~")
BAKE = ["trees", "poles", "props", "guardrails", "fences", "gutters", "road_look"]  # build flag --<key with dashes> FILE


def load(d):
    with open(os.path.join(d, "stage.json")) as f:
        return json.load(f)


def path(d, rel):
    return os.path.normpath(os.path.join(d, rel))


def asset(d, s, key, env, default):
    """An asset folder: the environment's, else stage.json `packs`' (relative to d), else the default under the assets."""
    pack = s.get("packs", {}).get(key)
    return os.environ.get(env) or (pack and path(d, os.path.expanduser(pack))) or f"{HOME}/rerbr-tracks/assets/{default}"


def flags(d, s, piece=None, no_edits=False, full_stage=None):
    polyhaven = asset(d, s, "polyhaven", "RBR_POLYHAVEN", "polyhaven")
    woods = asset(d, s, "woods_detail", "RBR_WOODS_DETAIL", "polyhaven-ground-look")
    surf_ground = asset(d, s, "surf_ground", "RBR_SURF_GROUND", "surf-ground")
    surf_woods = asset(d, s, "surf_woods", "RBR_SURF_WOODS", "surf-woods-2")
    ground_class = asset(d, s, "ground_class", "RBR_GROUND_CLASS", "ground-class")
    out = ["--route", path(d, s["route"]), "--cache", path(d, s.get("cache", "cache")), "--name", s["name"], "--replace"]
    lo, hi = piece or (s["from"], s["to"])
    out += ["--from", str(lo), "--to", str(hi)]
    if s.get("title") and not piece:
        out += ["--title", s["title"]]
    if "margin" in s and not piece:
        out += ["--margin", str(s["margin"])]
    if full_stage:
        out += ["--full-stage", full_stage]
    if piece and s.get("options", {}).get("rally_furniture", "off") != "off":
        # The rally's start and finish furniture stands only at the stage's own ends.
        ends = [float(lo) == float(s["from"]), float(hi) == float(s["to"])]
        out += ["--rally-ends", {(True, True): "both", (True, False): "start", (False, True): "finish"}.get(tuple(ends), "none")]

    def present(rel, what):
        if os.path.exists(path(d, rel)):
            return True
        print(f"stage.py: {what} {rel} is missing, left out", file=sys.stderr)
        return False

    bake = s.get("bake", {})
    for key in BAKE:
        if key == "props" and bake.get(key) == "osm":  # the OSM furniture alone, until a hand list takes its place
            out += ["--props", "osm"]
        elif key in bake and present(bake[key], key):
            out += ["--" + key.replace("_", "-"), path(d, bake[key])]
    if "--trees" in out:
        out += ["--tree-models", polyhaven]
    if not no_edits:
        for e in ([bake["edits"]] if isinstance(bake.get("edits"), str) else bake.get("edits", [])):
            if present(e, "edits"):
                out += ["--edits", path(d, e)]
    src = s.get("sources", {})
    for key in ("lidar", "picc"):
        if key in src and present(src[key], key):
            out += ["--" + key, path(d, src[key])]
    for key, value in s.get("options", {}).items():
        if key == "air":
            continue  # the object below: one --air-<key> flag each
        flag = "--" + key.replace("_", "-")
        if key == "road_texture":
            out += [flag, os.path.join(polyhaven, value)]
        elif key in ("ground_detail", "woods_detail"):
            if value:
                out += [flag, polyhaven if key == "ground_detail" else woods]
        elif key == "ground_class":
            if value:
                out += [flag, ground_class]
        elif key == "tuft_cards":
            if value:
                out += [flag, path(d, os.path.expanduser(value))]
        elif key == "mud_detail":
            if value:
                out += [flag, path(d, os.path.expanduser(value))]
        elif key in ("surf_ground", "surf_woods"):
            if value:
                out += [flag, surf_ground if key == "surf_ground" else surf_woods]
        elif value is not False and value is not None:
            out += [flag] + ([] if value is True else [str(value)])
    air = s.get("options", {}).get("air")
    if isinstance(air, dict):
        for key, value in air.items():
            if key == "grade":
                if present(path(d, value), "grade"):
                    out += ["--air-grade", path(d, value)]
            else:
                out += ["--air-" + key.replace("_", "-"), str(value)]
    elif air is not None:
        sys.exit("stage.py: options.air must be an object of [ReRbrAir] keys")
    return out


def get(d, s, key):
    ref, src = s.get("reference", {}), s.get("sources", {})
    if key in ("route", "cache"):
        return path(d, s.get(key, "cache"))
    if key in ("lidar", "picc"):
        return path(d, src[key])
    if key in ("video", "alignment"):
        return path(d, ref[key])
    if key == "margin":
        return str(s.get("margin", 0))
    return str(s[key])


def main(argv):
    if len(argv) < 3:
        sys.exit(__doc__)
    d, cmd, rest = argv[1], argv[2], argv[3:]
    s = load(d)
    if cmd == "get":
        print(get(d, s, rest[0]))
    elif cmd == "flags":
        piece, no_edits, full = None, False, None
        while rest:
            a = rest.pop(0)
            if a == "--piece":
                piece, rest = (rest[0], rest[1]), rest[2:]
            elif a == "--no-edits":
                no_edits = True
            elif a == "--full-stage":
                full, rest = rest[0], rest[1:]
            else:
                sys.exit(f"stage.py: unknown argument {a}")
        sys.stdout.write("".join(f + "\0" for f in flags(d, s, piece, no_edits, full)))
    else:
        sys.exit(__doc__)


main(sys.argv)
