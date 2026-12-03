#!/usr/bin/env python3
"""Fetch PICC (SPW, CC BY 4.0) features along a route from the public ArcGIS REST service, in EPSG:3812.

usage: picc-fetch.py ROUTE.geojson OUTDIR [BUFFER_M]
Writes OUTDIR/layer-<id>.json (Esri JSON features, attributes + geometry) for the layers the track maker reads.
No account, no personal data: one User-Agent, polygon-free polyline query with a buffer.
"""
import json, os, sys, time, urllib.parse, urllib.request

BASE = "https://geoservices.wallonie.be/arcgis/rest/services/TOPOGRAPHIE/PICC_VDIFF/MapServer"
LAYERS = [4, 5, 14, 15, 16, 32, 9, 10, 11, 12, 20]
UA = "rerbr-track-maker"

def post(url, data):
    req = urllib.request.Request(url, urllib.parse.urlencode(data).encode(), {"User-Agent": UA})
    for attempt in range(4):
        try:
            with urllib.request.urlopen(req, timeout=120) as r:
                return json.load(r)
        except Exception as e:
            print("retry", e, file=sys.stderr); time.sleep(2 + attempt * 3)
    raise SystemExit("failed " + url)

def main(route_path, out, buffer=300):
    os.makedirs(out, exist_ok=True)
    pts = json.load(open(route_path))
    coords = []
    for f in pts["features"] if "features" in pts else [pts]:
        g = f.get("geometry", f)
        if g["type"] == "LineString": coords += g["coordinates"]
        elif g["type"] == "MultiLineString":
            for l in g["coordinates"]: coords += l
    step = max(1, len(coords) // 250)
    line = [[c[0], c[1]] for c in coords[::step]] + [coords[-1][:2]]
    geom = json.dumps({"paths": [line], "spatialReference": {"wkid": 4326}})
    for lid in LAYERS:
        feats, offset = [], 0
        while True:
            r = post(f"{BASE}/{lid}/query", dict(f="json", geometry=geom, geometryType="esriGeometryPolyline", inSR=4326,
                outSR=3812, spatialRel="esriSpatialRelIntersects", distance=buffer, units="esriSRUnit_Meter",
                outFields="*", returnGeometry="true", resultOffset=offset, resultRecordCount=2000, orderByFields="OBJECTID"))
            if "error" in r: raise SystemExit(f"layer {lid}: {r['error']}")
            fs = r["features"]; feats += fs; offset += len(fs)
            if not fs or not r.get("exceededTransferLimit"): break
        json.dump({"layer": lid, "wkid": 3812, "features": feats}, open(f"{out}/layer-{lid}.json", "w"))
        print(lid, len(feats))

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], float(sys.argv[3]) if len(sys.argv) > 3 else 300)
