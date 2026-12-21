"""Compare Physical, NGP and Experimental against published evidence, without scoring agreement between simulators.

Run under scripts/heavy.sh after building the release examples listed in harness/README.md.
Use --read to render an existing batch without running any simulations.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
import re
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import engine_scorecard as engine  # noqa: E402
import tyre_scorecard as tyre  # noqa: E402
import vehicle_scorecard as vehicle  # noqa: E402

ROOT = vehicle.ROOT
PROFILES = vehicle.PROFILES
BENCH = ("tyre:", "tyre-ratio:", "thermal:")


def launch(work, jobs):
    def invoke(log, script, *args):
        with (work / f"{log}.log").open("w") as f:
            cmd = [sys.executable, "-IB", ROOT / "harness" / script, *args]
            subprocess.run(cmd, check=True, stdout=f, stderr=subprocess.STDOUT, cwd=ROOT)

    def engines():
        for p in ("physical", "experimental"):
            invoke(f"engine-{p}", "engine_scorecard.py", "--physics", p, "--json", work / f"engine-{p}.json")

    with ThreadPoolExecutor(3) as pool:
        tasks = [pool.submit(engines), pool.submit(invoke, "vehicle", "vehicle_scorecard.py", "--work", work),
                 pool.submit(invoke, "tyres", "tyre_scorecard.py", "--physics", ",".join(PROFILES),
                             "--only", "^(tyre:|tyre-ratio:|thermal:)", "--jobs", str(jobs),
                             "--work", work / "probes", "--json", work / "tyres.json")]
        for task in tasks:
            task.result()


def tyre_evidence(row):
    # Opt in by protocol. "fig" alone also occurs on simulated curves and inferred bands.
    key = row["id"]
    if key.startswith(("tarmac-brake-in-turn-", "tarmac-slide-direction-", "tarmac-trl-locked-over-peak-",
                       "tarmac-trl-wet-locked-over-peak-")) or key in {
        "tarmac-relaxation-length", "gravel-lat-end-over-max", "tarmac-mu-y10.5-over-peak",
    }:
        return "measurement"
    if key.startswith("tarmac-mz-"):
        return "model"
    if re.search(r"inferred|derived", row["precision"], re.I):
        return "inference"
    return "reference"


def result(value, lo, hi):
    if value is None or not math.isfinite(value):
        return "missing"
    if lo is None and hi is None:
        return "context"
    if lo is not None and value < lo:
        return "low"
    if hi is not None and value > hi:
        return "high"
    return "inside"


def assess(row):
    lo, hi = (engine.bound(row[k]) for k in ("low", "high"))
    values = {k: v if v is not None and math.isfinite(v) else None for k, v in row["values"].items()}
    status = {p: result(v, lo, hi) for p, v in values.items()}
    eligible = (row["evidence"] == "measurement" and lo is not None and hi is not None and lo < hi
                and all(status.get(p, "missing") != "missing" for p in PROFILES))
    return dict(row, values=values, low=lo, high=hi, status=status, comparable=eligible)


def checked_values(snapshot, row):
    rid = row["id"]
    band = [engine.bound(row[k]) for k in ("low", "high")]
    if snapshot["bands"].get(rid) != band:
        raise ValueError(f"{rid}: missing or changed band, regenerate the batch")
    return snapshot["values"][rid]


def collect(work):
    def load(name):
        return json.loads((work / f"{name}.json").read_text())

    t = load("tyres")
    v = load("vehicle")
    e = {p: load("engine-" + p) for p in ("experimental", "physical")}
    if set(t["settings"]["physics"]) != set(PROFILES) or any(x["settings"]["physics"] != p for p, x in e.items()):
        raise ValueError("unexpected profiles")
    rows = [dict(r, area="vehicle") for r in v["rows"]]
    pending = []
    for r in tyre.load_targets():
        if r["how"].startswith(BENCH):
            rows.append(dict(r, area="tyre", evidence=tyre_evidence(r), values=checked_values(t, r)))
        elif r["low"] or r["high"]:
            pending.append(dict(r, reason="stage protocol" if r["how"] != "none" else "no matching bench"))
    for r in engine.load_targets():
        values = {p: checked_values(snapshot, r) for p, snapshot in e.items()}
        if r["how"].split(":")[0] in engine.SAMPLES:
            present = any(math.isfinite(x) for x in values.values() if x is not None)
            if present and values["experimental"] != values["physical"]:
                raise ValueError(f"{r['id']}: shared bench disagrees across runs")
            rows.append(dict(r, area="shared", evidence="bench", values={"shared": values["physical"]}))
        else:
            rows.append(dict(r, area="engine", evidence="model" if "simulation" in r["precision"] else "proxy",
                             values=dict(values, ngp=None)))
    for profile in PROFILES:
        raw = t["raw"][profile]
        errors = {name: sample["error"] for name, sample in raw["tyre"].items()
                  if "error" in sample and not (profile == "physical" and "--tread" in tyre.TYRE_SURFACES[name][1])}
        if not raw["thermal"] or "error" in raw["thermal"]:
            errors["thermal"] = (raw["thermal"] or {}).get("error", "no thermal readings")
        if errors:
            raise ValueError(f"{profile} probe failure: {errors}")
    return {"commits": {"tyre": t["commit"], "vehicle": v["commit"],
                        **{f"engine-{p}": x["commit"] for p, x in e.items()}},
            "rows": [assess(r) for r in rows], "pending": pending, "trials": v["trials"], "runs": v["runs"], "figure": v["figure"]}


def cell(row, p):
    value = row["values"].get(p)
    if value is None:
        return "—"
    text = f"{value:.4g}"
    if p == "physical" and "physical/experimental" in row["values"]:
        other = row["values"]["physical/experimental"]
        return text + (" / —" if other is None else f" / {other:.4g}")
    if p in row.get("ranges", {}):
        lo, hi, count = row["ranges"][p]
        return f"{text} [{lo:.3g}–{hi:.3g}]" + (f" ({count}/9)" if count < 9 else "")
    return text + {"low": " ↓", "high": " ↑"}.get(row["status"][p], "")


def table(rows, shared=False):
    profiles = ("shared",) if shared else PROFILES
    columns = ["Test", "Reference", *[p.title() if p != "ngp" else "NGP" for p in profiles], "Evidence"]
    lines = ["| " + " | ".join(columns) + " |", "|" + "---|" * len(columns)]
    for r in rows:
        band = engine.band_text(r["low"], r["high"])
        label = r["evidence"]
        if (r["low"] is None) != (r["high"] is None):
            label = "bound" if label == "bound" else label + " bound"
        reference = (band + " " if band != ".." else "") + r["unit"]
        if r["area"] == "vehicle":
            reference += " · " + r["conditions"]
        fields = [r["id"], reference, *(cell(r, p) for p in profiles), label]
        lines.append("| " + " | ".join(x.replace("|", r"\|") for x in fields) + " |")
    return "\n".join(lines)


def markdown(data):
    rows = data["rows"]
    matched = [r for r in rows if r["comparable"]]
    surfaces = sorted({r["surface"] for r in matched})
    coverage = ", ".join(f"{sum(r['surface'] == s for r in matched)} {s}" for s in surfaces)
    hits = ", ".join(f"{p} {sum(r['status'][p] == 'inside' for r in matched)}/{len(matched)}" for p in PROFILES)
    lines = ["# Physical realism review", "",
             f"The selected tyre measurements cover {coverage}. In range by profile — {hits}." if matched
             else "No complete three-way tyre measurements.", "",
             "The comparisons use published ranges. A ↓ or ↑ marks a value below or above the range. "
             "A dash means unavailable. The JSON includes sources, precision, conditions and every control trial.",
             "", "## Where the tyre measurements separate the models", "",
             "Only selected two-sided experimental ranges with all three readings enter this section. "
             "The tests use different tyre constructions from the published rigs. Related slip points share data, "
             "and some data informed calibration. Treat these as specific checks, without an overall realism rank.", ""]
    for title, a, b in [("NGP inside the range and Physical outside", True, False),
                        ("Physical inside the range and NGP outside", False, True),
                        ("Both outside the range", False, False)]:
        subset = [r for r in matched if (r["status"]["ngp"] == "inside") == a and
                  (r["status"]["physical"] == "inside") == b]
        lines.extend(["### " + title, "", table(subset) if subset else "No qualifying rows.", ""])
    leads = [r for r in rows if r["area"] == "tyre" and not r["comparable"]
             and r["status"].get("ngp") == "inside" and r["status"].get("physical") in ("low", "high")]
    if leads:
        lines += ["### Other leads where NGP falls inside the reference and Physical falls outside", "",
                  "These comparisons have weaker evidence or different protocols. Use them to choose follow-up tests.",
                  "", table(leads), ""]
    lines += ["## Whole cars", "",
              "Each paired cell shows Physical against NGP first and against Experimental second. "
              "The rig matches turn braking separately for each pair. The steering ramp and the stage estimate "
              "have different protocols. Manufacturer times and road-tyre ranges give context.", "",
              "### Trail braking on gravel", "",
              "Velenis, Tsiotras & Lu (MED 2007), Fig. 3 reports normalized commands. "
              "The GC8 is a proxy for the instrumented Impreza. The Lancer repeats the same inputs for diagnosis. "
              "Each cell shows the 0.75/0.75 trial and [minimum–maximum] over brake and steering multipliers "
              "of 0.5, 0.75 and 1.0. All runs start at 77 km/h. The driver cannot correct the open-loop replay. "
              "Rear slip below 3 m/s is undefined.", ""]
    trail = [r for r in rows if r["how"].startswith("trail:")]
    lines += [table(trail), "", "### Impreza speed and rear slip", "",
              "Each entry gives km/h and degrees at the same instant. The paper values are approximate "
              "readings from Fig. 3c–d. Simulated values use the centre trial.", "",
              "| Time (s) | Paper | NGP | Experimental | Physical |", "|---|---|---|---|---|"]
    for i, (t, speed, slip) in enumerate(data["figure"]):
        cells = [f"{t:g}", f"{speed} / {slip}"]
        for p in PROFILES:
            _, v, beta = data["trials"]["impreza-gravel"][p]["0.75/0.75"]["trace"][i]
            cells.append(" / ".join("—" if x is None else f"{x:.1f}" for x in (v, beta)))
        lines.append("| " + " | ".join(cells) + " |")
    lines += ["", "### Pad tests", "", table([r for r in rows if r["area"] == "vehicle" and r not in trail])]
    for area, title, caption in [
        ("tyre", "Tyres", "Fiesta front wheel. Physical starts each point on a fresh catalogue tyre. "
         "NGP and Experimental use probed wheels. Worn starts are unavailable in Physical. "
         "Reference rows include mixed evidence, model rows use theoretical or fitted curves."),
        ("engine", "Installed Fiesta engine", "Experimental reads the pack. Physical builds the resolved driveline. "
         "NGP has no equivalent engine bench here. Road engines provide most of the comparison ranges."),
        ("shared", "Shared engine development checks", "Synthetic engines, model constants and restrictor rules "
         "run once in this table. These checks cannot distinguish the two calibrations.")]:
        subset = [r for r in rows if r["area"] == area]
        lines += ["", "## " + title, "", caption, ""]
        for p in (("shared",) if area == "shared" else PROFILES):
            bounded = [r for r in subset if r["low"] is not None or r["high"] is not None]
            measured = [r for r in bounded if r["status"].get(p, "missing") != "missing"]
            inside = sum(r["status"][p] == "inside" for r in measured)
            lines.append(f"- {p} has {len(measured)} of {len(bounded)} bounded readings, with {inside} in range.")
        lines.extend(["", table(subset, area == "shared")])
    lines += ["", "## Coverage", "", f"{len(matched)} tyre comparisons meet the selection criteria. "
              f"{len(data['pending'])} bounded legacy rows remain separate, including stage autopilot runs. "
              "The pad tests above keep their own conditions. See `pending` in report.json for the full list.", "",
              "Input revisions are " + ", ".join(f"{k} `{v}`" for k, v in data["commits"].items()) + ".", ""]
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--jobs", type=int, default=8, help="parallel tyre probes")
    parser.add_argument("--read", action="store_true", help="only combine the saved JSON scorecards")
    args = parser.parse_args()
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    if not args.read:
        launch(work, args.jobs)
    data = collect(work)
    (work / "report.json").write_text(json.dumps(data, indent=2, allow_nan=False, ensure_ascii=False) + "\n")
    (work / "report.md").write_text(markdown(data))
    print(work / "report.md")


if __name__ == "__main__":
    main()
