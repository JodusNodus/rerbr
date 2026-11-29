#!/usr/bin/env python3
"""Reads a track-maker stage folder's stage.json (see stage.example.json): the one source of the build's flag list.

  stage.py STAGE_DIR flags [--piece FROM TO] [--no-edits] [--full-stage DIR]   NUL-separated `build` flags
  stage.py STAGE_DIR get KEY      name, title, route, from, to, cache, lidar, picc, video, alignment: one line, paths absolute

Paths in stage.json are relative to STAGE_DIR; an optional input whose file is missing is left out (a note on stderr).
Asset folders come from the environment: RBR_POLYHAVEN (default ~/rerbr-tracks/assets/polyhaven; tree models, ground
detail and the road texture's folder) and RBR_WOODS_DETAIL (default ~/rerbr-tracks/assets/polyhaven-ground-look),
RBR_SURF_GROUND (default ~/rerbr-tracks/assets/surf-ground) and RBR_SURF_WOODS (default ~/rerbr-tracks/assets/surf-woods-2).
"""
import json, os, sys

HOME = os.path.expanduser("~")
BAKE = ["trees", "poles", "props", "guardrails", "fences", "gutters", "road_look"]  # build flag --<key with dashes> FILE


def load(d):
    with open(os.path.join(d, "stage.json")) as f:
        return json.load(f)


def path(d, rel):
    return os.path.normpath(os.path.join(d, rel))


def flags(d, s, piece=None, no_edits=False, full_stage=None):
    polyhaven = os.environ.get("RBR_POLYHAVEN", f"{HOME}/rerbr-tracks/assets/polyhaven")
    woods = os.environ.get("RBR_WOODS_DETAIL", f"{HOME}/rerbr-tracks/assets/polyhaven-ground-look")
    surf_ground = os.environ.get("RBR_SURF_GROUND", f"{HOME}/rerbr-tracks/assets/surf-ground")
    surf_woods = os.environ.get("RBR_SURF_WOODS", f"{HOME}/rerbr-tracks/assets/surf-woods-2")
    ground_class = os.environ.get("RBR_GROUND_CLASS", f"{HOME}/rerbr-tracks/assets/ground-class")
    out = ["--route", path(d, s["route"]), "--cache", path(d, s.get("cache", "cache")), "--name", s["name"], "--replace"]
    lo, hi = piece or (s["from"], s["to"])
    out += ["--from", str(lo), "--to", str(hi)]
    if s.get("title") and not piece:
        out += ["--title", s["title"]]
    if full_stage:
        out += ["--full-stage", full_stage]

    def present(rel, what):
        if os.path.exists(path(d, rel)):
            return True
        print(f"stage.py: {what} {rel} is missing, left out", file=sys.stderr)
        return False

    bake = s.get("bake", {})
    for key in BAKE:
        if key in bake and present(bake[key], key):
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
