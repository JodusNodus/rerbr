"""The physical car's tyre temperatures against a real GT86's: its track logs driven by `gt86_replay.py`, the model's skin
against the infrared readings of the tread, its carcass against the gas temperature the tyre pressure gives.

What it gives on 27 drives of ten minutes or more, 13 of them from cold tyres, session means after five minutes:

- Real surface 72-76 °C. Our tread, which grip, wear and the HUD read, 57-70. Our skin, which nothing reads, 32-35: the road
  takes its heat too easily and the tread gives it too little (`gt86_trials.py weather`).
- Real gas 60-69 °C on the cold starts, our carcass 52-64. The rises of tread and carcass over 9.5 minutes stay within 6 K of
  the real ones, and the absolute pressure rises by 10 %.
- A real lap's cornering stays within 2 % from 50 to 100 °C of surface (387 laps) and is 2-3 % less at 40-50 (8 laps). Ours
  takes up to 3 % at 90-100 °C.
- These are track tyres: the warm-up and the width of the window carry over as mechanisms, a rally tyre's temperatures do not.

    cargo build --release -p rerbr-car-physics --example replay
    python3 harness/gt86_heat.py                            # needs numpy and duckdb
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta
from pathlib import Path

import numpy as np

import gt86_replay as gt86

WHEELS = gt86.WHEELS
ATMOSPHERE_BAR = 1.01325
# The pressure sensor at speed v reads 1 / (1 + KAPPA v^2) of the gas's (the logs' project, its tyre model's 2.2a': 3 % at 200 km/h).
KAPPA = 0.03 / (200 / 3.6) ** 2


def weather(logs, session):
    """The air's temperature and the road's (the logs' own rule: up to 10 K over the air by the clear share of the sky)."""
    import duckdb

    start = datetime.strptime(session[:17], "%Y-%m-%d_%H%M%S") - timedelta(hours=9)  # the id's clock is Japan's
    track = next(t for t in ("fuji", "sodegaura", "tsukuba_2000", "motegi") if t[:7] in session)
    hour = (start + timedelta(minutes=30)).strftime("%Y-%m-%dT%H:00")
    file = logs / f"data/tire_dataset/weather_hourly/{track}/{start.year}.parquet"
    air, cloud = duckdb.connect().execute(
        "select temperature_2m, cloud_cover from read_parquet(?) where ts_utc = ?", [str(file), hour]).fetchone()
    return air, air + 10 * (1 - cloud / 100)


def first_refresh(t, pressure, valve, lap):
    """First live TPMS pair, using the logger's first-lap rule (the logs' project, its tyre model's §1.0a′).
    Check the packets before interpolation and speed correction. Neither implies a new reading.
    """
    changed = np.flatnonzero((pressure != pressure[0]) | (valve != valve[0]))
    if not len(changed):
        return np.inf
    step = np.flatnonzero((pressure != pressure[0]) & (lap == lap[0]))
    # A large early jump can follow a temperature-only update from a sleeping sensor.
    if len(step) and t[step[0]] - t[0] <= 60 and abs(pressure[step[0]] - pressure[0]) >= .078:
        return t[step[0]]
    return t[changed[0]]


def tyres(logs, s):
    """The log's tread and gas temperatures on its 50 Hz clock (°C), or None where a wheel has none."""
    import duckdb

    db, path = duckdb.connect(), str(next(logs.glob(f"data/tire_dataset/timeseries/*/{s['id']}.parquet")))

    def spot(channel):
        a = db.execute(f"select t_session_s as t, {channel} as x from read_parquet(?) where {channel} > -50 order by 1",
                       [path]).fetchnumpy()
        return np.interp(s["t"], a["t"], a["x"]) if len(a["t"]) > 500 else None

    out = {}
    refresh = []
    for w in WHEELS:
        # Of eight spots across the tread the outermost ones partly miss it: the middle four.
        spots = [spot(f"surf_temp_{w}_ch{i}_c") for i in range(3, 7)]
        a = db.execute(f"""select t_session_s as t, tpms_press_{w}_bar as p, tpms_temp_{w}_c as temp, lap_num as lap
                            from read_parquet(?) where tpms_press_{w}_bar > 0.8 and tpms_temp_{w}_c > -50 order by 1""",
                       [path]).fetchnumpy()
        if len(a["t"]) <= 500 or any(x is None for x in spots):
            return None
        refresh.append(first_refresh(a["t"], a["p"], a["temp"], a["lap"]))
        bar, valve = (np.interp(s["t"], a["t"], a[key]) for key in ("p", "temp"))
        out |= {"ir_" + w: np.mean(spots, axis=0), "valve_" + w: valve, "bar_" + w: (bar + 1) * (1 + KAPPA * s["v"] ** 2)}
    out["all_refreshed"] = max(refresh)
    return out


def stint(*outputs):
    """First ten-minute or longer stretch where every replay is running without a reset."""
    moving = np.logical_and.reduce([o["stopped"] == 0 for o in outputs])
    return next((slice(a, b) for a, b in gt86.spans(moving) if (b - a) * 0.02 >= 600), None)


def departure(s):
    """First sample above the replay's launch speed. Its first driven output is one sample later."""
    return int(np.argmax(s["v"] > 9))


def prepare(logs, s):
    x = tyres(logs, s)
    if x is None:
        return None
    go = departure(s)
    first = slice(go, go + 500)
    cold = np.mean([np.median(x["valve_" + w][first]) for w in WHEELS])
    for w in WHEELS:  # the gas law from the first ten seconds' pressure and valve temperature
        x["gas_" + w] = (np.median(x["valve_" + w][first]) + 273.15) * x["bar_" + w] / np.median(x["bar_" + w][first]) - 273.15
    air, road = weather(logs, s["id"])
    x["fill"] = {"fill_" + w: 100 * (np.median(x["bar_" + w][first]) - 1) for w in WHEELS}
    return s | x | {"conditions": {"air": air, "road": road, "start": max(cold, air)}}


def smooth(x, seconds):
    n = round(seconds / 0.02)
    total, i = np.cumsum(np.r_[0, x]), np.arange(len(x))
    low, high = np.maximum(i - n // 2, 0), np.minimum(i + n // 2 + 1, len(x))
    return (total[high] - total[low]) / (high - low)


def pressure_rise(record, wheel, span):
    """Absolute pressure rise (%) from the first ten seconds to the 95th percentile."""
    key = "kpa_" + wheel
    # The logger's speed correction uses a nominal one bar. Compare gauge readings
    # converted to the same atmospheric reference as the pressure model.
    gauge = record[key][span] / 100 if key in record else record["bar_" + wheel][span] - 1
    bar = gauge + ATMOSPHERE_BAR
    return 100 * (np.percentile(bar, 95) / np.median(bar[:500]) - 1)


def cold_start(s):
    """Where the valve is close to ambient, it approximates the gas temperature at departure."""
    return s["conditions"]["start"] - s["conditions"]["air"] < 12


def warm_up(logs, out, stints, cold):
    """The mean rise since the start, K, of the cold starts at these minutes."""
    print(f"rise after 1, 3, 6 and 9.5 min, K, {len(cold)} cold starts:")
    for name, take in (("real surface", lambda i, w: logs[i]["ir_" + w]), ("real inside", lambda i, w: logs[i]["gas_" + w]),
                       ("skin", lambda i, w: out[i]["skin_" + w]), ("tread", lambda i, w: out[i]["tread_" + w]),
                       ("carcass", lambda i, w: out[i]["carcass_" + w])):
        rise = [np.mean([smooth(x, 10)[stints[i].start + int(m * 3000)] - x[stints[i].start + 1] for i in cold for w in WHEELS
                         for x in (take(i, w),)]) for m in (1, 3, 6, 9.5)]
        print(f"  {name:14s}" + "".join(f"{r:6.0f}" for r in rise))


def grip(logs, laps):
    """Each lap's cornering (97th percentile of lateral g over 0.5 s) over its session's best three, by tread temperature."""
    rows = []
    for s in logs:
        session = []
        for a, b in laps.get(s["id"], []):
            m = (s["t"] >= a) & (s["t"] < b) & (s["v"] > 15)
            if m.sum() > 2000:
                session.append((np.mean([s["ir_" + w][m].mean() for w in WHEELS]), np.percentile(smooth(np.abs(s["lat"]), 0.5)[m], 97)))
        if len(session) > 4:
            session = np.array(session)
            rows.append(np.c_[session[:, 0], session[:, 1] / np.sort(session[:, 1])[-3:].mean()])
    rows = np.concatenate(rows)
    print("cornering by the lap's mean surface temperature, over the session's best:")
    for low in range(40, 100, 10):
        m = (rows[:, 0] >= low) & (rows[:, 0] < low + 10)
        if m.sum() > 4:
            print(f"  {low}-{low + 10} C: {np.median(rows[m, 1]):.3f} ({m.sum()} laps)")


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--logs", type=Path, default=gt86.LOGS)
    o = a.parse_args()
    laps = gt86.full_laps(o.logs)
    with ThreadPoolExecutor(8) as pool:
        logs = [s for s in pool.map(lambda s: prepare(o.logs, s), gt86.sessions(o.logs, "2025-07-24", "2026-04-05", 1.2)) if s]
    out = gt86.run(logs, {})
    stints = [stint(x) for x in out]
    drives = [i for i, k in enumerate(stints) if k]
    cold = [i for i in drives if cold_start(logs[i])]
    print(f"{len(drives)} drives of ten minutes or more, {len(cold)} of them cold starts; means after five minutes, C")
    hot = {i: slice(stints[i].start + 15000, stints[i].stop) for i in drives}
    mean = lambda source, name, which: "".join(f"{np.mean([source[i][f'{name}_{w}'][hot[i]].mean() for i in which]):6.0f}" for w in WHEELS)
    print(" " * 30 + "".join(f"{w:>6s}" for w in WHEELS))
    for label, source, name, which in (
            ("real surface", logs, "ir", drives), ("skin", out, "skin", drives), ("tread", out, "tread", drives),
            ("real inside (cold starts)", logs, "gas", cold), ("carcass (cold starts)", out, "carcass", cold)):
        print(f"  {label:28s}" + mean(source, name, which))
    warm_up(logs, out, stints, cold)
    real, ours = (np.concatenate([(x - smooth(x, 30))[hot[i]] for i in drives for w in WHEELS for x in (source[i][name + w],)])
                  for source, name in ((logs, "ir_"), (out, "skin_")))
    print(f"corner to straight, the surface's sd within 30 s: real {real.std():.1f} K, skin {ours.std():.1f} K, r {np.corrcoef(real, ours)[0, 1]:.2f}")
    for source in (logs, out):
        rise = [pressure_rise(source[i], w, stints[i]) for i in cold for w in WHEELS]
        print(f"{'real' if source is logs else 'car'} absolute pressure rise from cold: {np.median(rise):.1f} %")
    grip(logs, laps)


if __name__ == "__main__":
    main()
