#!/usr/bin/env python3
"""Reads the CSVs `rbr-standalone --car-tests --ct-tests ffb` wrote (OUT/ffb/<car>-<physics>-<surface>-<schedule>.csv, the
autopilot traces of the stage drives separately) and prints the force-feedback metrics per physics as markdown tables
(measurement tooling, `notes/physical-car.md` "Force feedback, three physics"); with --plots DIR it draws the force
against lateral g and front slip, the sine runs and the force's spectrum.

  scripts/ffb-compare.py OUT_DIR [--surface tarmac] [--plots DIR] [--lock-deg DEG]

Force is the wheel's force before the player's settings (NGP's curve at the car's sensitivity, -1..1, positive
centres a left turn); `force_tyres` is the same curve over the torque rebuilt from NGP's front tyres (the viewer's
"from the tyres" model), empty for the physical car, whose torque is already the tyres'.
"""
import argparse
import glob
import os
import re
import sys

import numpy as np

RATE = 720.0
PHYSICS = ["ngp", "experimental", "physical"]


TARGET = 0.65  # `rbr_input::ffb::load::TARGET`: the force the player's sensitivity puts the line's 0.65 at
LN_BASE = np.log(0.975)
# The user's per-car sensitivity percentages, gravel / tarmac / snow (launcher-settings.ini `[ffb_cars]`, 2026-12-18),
# by car name prefix; used for the line force.
USER_PERCENT = {"Ford_Fiesta": (500, 500, 280), "VW_Golf": (280, 180, 280), "Porsche_911_SC_RS": (280, 175, 280)}


def line(torque, sensitivity, percent):
    """The wheel's force at linearity 100 (`rbr_input::ffb::shape`): TARGET at the torque where NGP's curve gives TARGET
    at the percentage `percent` of the car's sensitivity, linear below and held at 1."""
    x = np.abs(torque) * 100.0 / sensitivity
    at_target = percent / 100.0 * np.log1p(-TARGET) / LN_BASE
    return np.sign(torque) * np.minimum(1.0, TARGET * x / at_target)


def load(path, percent=100.0):
    raw = np.genfromtxt(path, delimiter=",", names=True)
    d = {name: raw[name] for name in raw.dtype.names}
    sens = d["sens"]
    d["line_torque"] = line(d["torque"], sens, percent)
    d["line_tyres"] = line(d["torque_tyres"], sens, percent) if np.isfinite(d["torque_tyres"]).any() else np.full_like(sens, np.nan)
    return d


def smooth(x, seconds, rate=RATE):
    n = max(1, int(seconds * rate))
    k = np.ones(n) / n
    return np.convolve(np.pad(x, (n // 2, n - 1 - n // 2), mode="edge"), k, mode="valid")


def band_rms(x, bands=((0.0, 2.0), (2.0, 10.0), (10.0, RATE / 2))):
    """RMS of x in each band (Welch, Hann, 2048-sample segments, 50 % overlap)."""
    seg = 2048
    if len(x) < seg:
        return [float("nan")] * len(bands)
    w = np.hanning(seg)
    psd = np.zeros(seg // 2 + 1)
    count = 0
    for s in range(0, len(x) - seg + 1, seg // 2):
        part = x[s : s + seg]
        part = (part - part.mean()) * w
        psd += np.abs(np.fft.rfft(part)) ** 2
        count += 1
    psd /= count * (w**2).sum() * RATE / 2 / 1  # one-sided density, V^2/Hz
    f = np.fft.rfftfreq(seg, 1 / RATE)
    df = f[1] - f[0]
    return [float(np.sqrt(psd[(f >= lo) & (f < hi)].sum() * df)) for lo, hi in bands]


def lag_ms(x, ref, hz):
    """The lag of x behind ref (ms; negative: x leads) within a quarter period of the sine at `hz`, where the
    correlation (signed) is largest in size."""
    x = x - x.mean()
    ref = ref - ref.mean()
    reach = int(RATE / hz / 4)
    best = (0, 0.0)
    for lag in range(-reach, reach + 1):
        a, b = (x[lag:], ref[: len(ref) - lag]) if lag >= 0 else (x[:lag], ref[-lag:])
        c = float(np.dot(a, b) / (np.linalg.norm(a) * np.linalg.norm(b) + 1e-12))
        if abs(c) > abs(best[1]):
            best = (lag, c)
    return best[0] * 1000 / RATE, best[1]


def ramp(d, col="force"):
    f = d[col]
    since = d["since"]
    v = d["speed"]
    steer = d["steer"]
    g = smooth(d["glat"], 0.25)
    out = {}
    m = (since > 0.5) & (steer > 0.004) & (steer < 0.04)
    if m.sum() > 20:
        slope = np.polyfit(steer[m] * 100, f[m], 1)[0]
        out["grad"] = slope  # force per 1 % of lock
    m = (since > 0.5) & (g > 0.1) & (g < 0.4)
    if m.sum() > 20:
        out["g_slope"] = np.polyfit(g[m], f[m], 1)[0]  # force per g
    fs = smooth(f, 0.1)
    run = since > 0.5
    k = np.argmax(np.where(run, fs, -9))
    out["peak"] = float(fs[k])
    out["g_at_peak"] = float(g[k])
    out["steer_at_peak"] = float(steer[k])
    out["min"] = float(fs[run].min())
    out["g_max"] = float(g[run].max())
    # the force once the car is at its lateral limit: over the last fifth of the run's span
    last = run & (since > 0.8 * since.max())
    out["end"] = float(fs[last].mean())
    out["end_g"] = float(g[last].mean())
    out["drop"] = out["peak"] - out["end"]
    sat = run & (v > 8)
    out["sat"] = float((np.abs(f[sat]) > 0.95).mean())
    out["end_over_peak"] = out["end"] / out["peak"] if out["peak"] else float("nan")
    al = smooth((d["alpha_l"] + d["alpha_r"]) / 2, 0.25)
    out["alpha_at_peak"] = float(al[k])
    neg = np.where(run & (fs < 0) & (g > 0.3))[0]
    out["alpha_at_zero"] = float(al[neg[0]]) if len(neg) else float("nan")
    out["sign_flip"] = float((fs[run & (g > 0.3)] < 0).mean())
    out["rms"] = float(np.sqrt((f[run] ** 2).mean()))
    return out


def sine(d, hz):
    f, s, g = d["force"], d["steer"], smooth(d["glat"], 0.05)
    m = d["since"] > 2.0
    out = {"rms": float(np.sqrt((f[m] ** 2).mean())), "peak": float(np.abs(f[m]).max())}
    out["lag_steer"], out["corr_steer"] = lag_ms(f[m], s[m], hz)
    out["lag_g"], out["corr_g"] = lag_ms(f[m], g[m], hz)
    out["bands"] = band_rms(f[m])
    return out


def rest(d):
    f, s = d["force"], d["steer"]
    still = (d["since"] > 1.0) & (d["since"] < 4.9)
    move = d["since"] > 5.2
    out = {"still_rms": float(np.sqrt((f[still] ** 2).mean())), "still_peak": float(np.abs(f[still]).max())}
    big = move & (np.abs(s) > 0.9)
    out["centring"] = float((np.sign(s[big]) * f[big]).mean()) if big.any() else float("nan")
    out["bands_still"] = None
    out["hf"] = float(np.sqrt(((f[move] - smooth(f[move], 0.1)) ** 2).mean()))
    out["reversals"] = int(((np.sign(f[move][1:]) * np.sign(f[move][:-1])) < 0).sum())
    return out


def curve(torque, sensitivity):
    """NGP's curve (`car_body::ffb_curve::curve`): sign(T) (1 - 0.975^(|T| 100 / S))."""
    return np.sign(torque) * (1 - 0.975 ** (np.abs(torque) * 100.0 / sensitivity))


def grid(t, x, step=0.007):
    """x resampled on a `step` grid by the mean over each cell (the physical car's headless trace is on 7 ms)."""
    edges = np.arange(t[0], t[-1], step)
    idx = np.searchsorted(edges, t, side="right") - 1
    ok = (idx >= 0) & (idx < len(edges))
    sums = np.bincount(idx[ok], weights=x[ok], minlength=len(edges))
    counts = np.bincount(idx[ok], minlength=len(edges))
    return edges, np.where(counts > 0, sums / np.maximum(counts, 1), np.nan)


def stage_metrics(path, sens, torque=None, percent=None):
    """The autopilot trace's columns (`# step time speed thr brk gear engine x y z off str locked wfl wfr wrl wrr ffb
    glong glat ...`) as the stage drive's force metrics, on a 7 ms grid."""
    raw = np.genfromtxt(path, comments=None, skip_header=1, usecols=range(0, 20))
    t, speed, steer, own, glat = raw[:, 1], raw[:, 2], raw[:, 11], raw[:, 17], raw[:, 19]
    torque = own if torque is None else torque
    _, v = grid(t, speed)
    _, st = grid(t, steer)
    _, tq = grid(t, torque)
    _, g = grid(t, glat)
    ok = np.isfinite(v) & np.isfinite(tq)
    v, st, tq, g = v[ok], st[ok], tq[ok], g[ok]
    f = curve(tq, sens) if percent is None else line(tq, sens, percent)
    gs = smooth(g, 0.25, 1 / 0.007)
    moving = v > 8
    out = {"seconds": float(moving.sum() * 0.007), "vmean": float(v[moving].mean())}
    fm = f[moving]
    out["rms"] = float(np.sqrt((fm**2).mean()))
    out["peak"] = float(np.abs(fm).max())
    out["sat95"] = float((np.abs(fm) > 0.95).mean())
    out["sat99"] = float((np.abs(fm) > 0.99).mean())
    cornering = moving & (np.abs(gs) > 0.3)
    out["corner_share"] = float(cornering.sum() / max(moving.sum(), 1))
    out["wrong_way"] = float(((tq[cornering] * gs[cornering]) < 0).mean()) if cornering.any() else float("nan")
    out["corner_force"] = float(np.abs(f[cornering]).mean()) if cornering.any() else float("nan")
    out["corner_torque"] = float(np.abs(tq[cornering]).mean()) if cornering.any() else float("nan")
    bins = [(0.0, 0.1), (0.1, 0.3), (0.3, 0.5), (0.5, 0.8), (0.8, 3.0)]
    out["by_g"] = []
    for lo, hi in bins:
        m = moving & (np.abs(gs) >= lo) & (np.abs(gs) < hi)
        out["by_g"].append((float(np.abs(tq[m]).mean()) if m.sum() > 50 else float("nan"), float(m.sum() * 0.007)))
    # the force's bands (grid is 143 Hz: the top band is 10-71 Hz)
    seg = 1024
    w = np.hanning(seg)
    rate = 1 / 0.007
    psd = np.zeros(seg // 2 + 1)
    n = 0
    fv = np.where(moving, f, np.nan)
    for a in range(0, len(fv) - seg, seg // 2):
        part = fv[a : a + seg]
        if np.isnan(part).any():
            continue
        psd += np.abs(np.fft.rfft((part - part.mean()) * w)) ** 2
        n += 1
    if n:
        psd /= n * (w**2).sum() * rate / 2
        fr = np.fft.rfftfreq(seg, 1 / rate)
        df = fr[1] - fr[0]
        out["bands"] = [float(np.sqrt(psd[(fr >= lo) & (fr < hi)].sum() * df)) for lo, hi in ((0, 2), (2, 10), (10, 71))]
    # the lag behind the steering and the lateral g over the whole drive (signals below 5 Hz)
    if moving.sum() > 2000:
        lo = smooth(np.where(moving, f, 0.0), 0.05, rate)
        ls = smooth(np.where(moving, st, 0.0), 0.05, rate)
        lg = smooth(np.where(moving, g, 0.0), 0.05, rate)
        out["lag_steer"] = lag_gen(lo, ls, rate)
        out["lag_g"] = lag_gen(lo, lg, rate)
    return out


def bandpass(x, lo, hi, rate=RATE):
    """x with only its lo-hi Hz content (zero phase, an FFT mask over the whole series)."""
    spectrum = np.fft.rfft(x - np.nanmean(x))
    f = np.fft.rfftfreq(len(x), 1 / rate)
    spectrum[(f < lo) | (f >= hi)] = 0
    return np.fft.irfft(spectrum, len(x))


def r2(y, regressors):
    """The share of y's variance a least-squares fit on the regressors (columns, no intercept) explains."""
    if y.var() == 0:
        return float("nan")
    x = np.column_stack(regressors)
    coef = np.linalg.lstsq(x, y, rcond=None)[0]
    return float(1 - (y - x @ coef).var() / y.var())


def clarity(d, lo=0.3, hi=10.0):
    """How clear the force is on a stage drive (720 Hz columns in `d`: speed thr glat, the column torque `tau`, the
    front axle's lateral force `fy` and load `fz`, the driven wheels' longitudinal forces `fxl` `fxr`, and for the
    physical car the torque's parts `align lateral longitudinal load`), over lo-hi Hz above 8 m/s:
    R2 of the torque on the axle's lateral force, on its utilisation (Fy / Fz), on both with the load; the parts'
    shares of the torque's variance (cov(part, total) / var(total), they add up to 1) in all driving and in corners
    (|g| > 0.3) on the throttle (> 0.3) and off it (< 0.05); the part's rms by band."""
    d = {k: np.nan_to_num(v) for k, v in d.items()}  # the reference's csv has NaN rows where a wheel is off the ground
    n = len(d["speed"])
    moving = (d["speed"] > 8) & (np.arange(n) > 2000)
    tq = bandpass(d["tau"], lo, hi)[moving]
    fy = bandpass(d["fy"], lo, hi)[moving]
    fz = bandpass(d["fz"], lo, hi)[moving]
    util = bandpass(d["fy"] / np.maximum(d["fz"], 100.0), lo, hi)[moving]
    out = {"rms": float(tq.std()), "r2_fy": r2(tq, [fy]), "r2_util": r2(tq, [util]), "r2_fy_fz": r2(tq, [fy, fz])}
    if "align" in d:
        parts = {k: bandpass(d[k], lo, hi)[moving] for k in ("align", "lateral", "longitudinal", "load")}
        total = sum(parts.values())
        glat, thr = np.abs(d["glat"][moving]), d["thr"][moving]
        for name, m in (("all", glat >= 0), ("corner_on", (glat > 0.3) & (thr > 0.3)), ("corner_off", (glat > 0.3) & (thr < 0.05))):
            v = total[m].var()
            out[name] = {k: float(np.cov(p[m], total[m])[0, 1] / v) if v else float("nan") for k, p in parts.items()}
            out[name]["rms"] = float(total[m].std())
            out[name]["rms_long"] = float(parts["longitudinal"][m].std())
            out[name]["n"] = int(m.sum())
        out["bands"] = {
            k: [float(np.sqrt(np.mean(bandpass(d[k], a, b)[moving] ** 2))) for a, b in ((0.3, 2), (2, 10), (10, 30), (30, 71))]
            for k in parts
        }
        out["r2_long_dfx"] = r2(
            parts["longitudinal"], [bandpass(d["fxl"] - d["fxr"], lo, hi)[moving], bandpass(d["fxl"] + d["fxr"], lo, hi)[moving]]
        )
    return out


def stage_force(r):
    """The line force's rms and its mean |force| in corners from the drive's torque column (`r[1]`, N m before the
    curve) at the sensitivity percentage `r[3]` of S `r[4]`."""
    d = r[2]
    f = line(r[1], r[4], r[3])
    moving = d["speed"] > 8
    corner = moving & (np.abs(smooth(d["glat"], 0.25)) > 0.3)
    return float(np.sqrt((f[moving] ** 2).mean())), float(np.abs(f[corner]).mean())


def stage_torque(r):
    """The drive's column torque (`r[1]`, N m before the curve): rms above 8 m/s, mean |.| in corners (|g| > 0.3), peak."""
    d = r[2]
    moving = d["speed"] > 8
    corner = moving & (np.abs(smooth(d["glat"], 0.25)) > 0.3)
    t = np.abs(np.nan_to_num(r[1]))
    return float(np.sqrt((t[moving] ** 2).mean())), float(t[corner].mean()), float(np.percentile(t[moving], 99.9))


def clarity_report(directory, ref, percent):
    """`directory`: <car>-<stage>-physical.trace (autopilot with --trace-wheels at RERBR_DRIVE_HZ=720), and the reference
    <ref>-<stage>-experimental.trace/.csv (--steer-breakdown) there too; `percent`: {car prefix: (gravel, tarmac)}
    the line force's sensitivity percentages (the reference's: key `ref`)."""

    def read(path):
        with open(path) as f:
            names = f.readline().lstrip("# ").split()
        raw = np.genfromtxt(path, skip_header=1, comments=None)
        return {h: raw[:, i] for i, h in enumerate(names) if i < raw.shape[1]}

    rows = {}
    sens = 115.0  # the Golf's `ForceFeedbackSensitivity_NGP`; the reference's own (csv header) where there is one
    for stage in ("504", "345", "615"):
        idx = {"504": 1, "345": 0, "615": 2}[stage]  # the percentages' order: gravel, tarmac, snow

        def pc(car):
            return next(v[idx] for k, v in percent.items() if car.startswith(k))

        c = os.path.join(directory, f"{ref}-{stage}-experimental.csv")
        if os.path.exists(c):
            t = read(os.path.join(directory, f"{ref}-{stage}-experimental.trace"))
            with open(c) as f:
                header = f.readline()
            sens = float(re.search(r"sensitivity=([\d.]+)", header).group(1)) if "sensitivity=" in header else sens
            raw = np.genfromtxt(c, delimiter=",", names=True, skip_header=1)
            n = min(len(t["speed"]), len(raw["levers"]))
            d = {k: t[k][:n] for k in ("speed", "thr", "glat")}
            d.update(tau=raw["levers"][:n], fy=raw["t0_fy"][:n] - raw["t1_fy"][:n], fz=raw["t0_fz"][:n] + raw["t1_fz"][:n],
                     fxl=raw["t0_fx"][:n], fxr=-raw["t1_fx"][:n])  # NGP's right wheel is mirrored (fy and fx)
            rows[(ref, stage)] = (clarity(d), d["tau"], d, pc(ref), sens)
        for f in sorted(glob.glob(os.path.join(directory, f"*-{stage}-physical.trace"))):
            car = os.path.basename(f)[: -len(f"-{stage}-physical.trace")]
            t = read(f)
            d = {k: t[k] for k in ("speed", "thr", "glat", "align", "lateral", "longitudinal", "load")}
            d.update(tau=t["align"] + t["lateral"] + t["longitudinal"] + t["load"], fy=t["fl_fy"] + t["fr_fy"],
                     fz=t["fl_fz"] + t["fr_fz"], fxl=t["fl_fx"], fxr=t["fr_fx"])
            rows[(car, stage)] = (clarity(d), t["ffb"], d, pc(car), sens)
    for stage in ("504", "345", "615"):
        cols = [k for k in rows if k[1] == stage]
        if not cols:
            continue
        print(f"\n### clarity, RSF {stage} (0.3-10 Hz, above 8 m/s)\n")
        print("| metric | " + " | ".join(c[0] for c in cols) + " |")
        print("|---|" + "---|" * len(cols))

        def line_(name, fn):
            print(f"| {name} | " + " | ".join(fn(rows[c]) for c in cols) + " |")

        line_("sensitivity % of the line force", lambda r: f"{r[3]}")
        line_("force rms / corner force (|g| > 0.3), line", lambda r: "{:.3f} / {:.3f}".format(*stage_force(r)))
        line_("torque before the curve: rms / mean |.| in corners / peak (99.9 %), N m", lambda r: "{:.1f} / {:.1f} / {:.1f}".format(*stage_torque(r)))
        ref_col = next((c for c in cols if c[0] == ref), None)
        if ref_col:
            # the FFB_LEVEL (physical/ffb.rs, 1.15, already in the trace's column) that would match the reference per figure
            line_("physical / reference torque (rms, corners, peak); level that matches = 1.15 / that",
                  lambda r: "" if r is rows[ref_col] else "{:.2f} / {:.2f} / {:.2f}; {:.2f} / {:.2f} / {:.2f}".format(
                      *[a / b for a, b in zip(stage_torque(r), stage_torque(rows[ref_col]))],
                      *[1.15 * b / a for a, b in zip(stage_torque(r), stage_torque(rows[ref_col]))]))
        line_("R2 torque on the front axle's Fy / Fy/Fz / Fy, Fz", lambda r: f"{r[0]['r2_fy']:.2f} / {r[0]['r2_util']:.2f} / {r[0]['r2_fy_fz']:.2f}")
        for k in ("all", "corner_on", "corner_off"):
            line_(f"parts' share of the variance, {k}: align / lateral / longitudinal / load",
                  lambda r, k=k: "" if k not in r[0] else "{align:.2f} / {lateral:.2f} / {longitudinal:.2f} / {load:.2f}".format(**r[0][k]))
            line_(f"torque rms, longitudinal part rms, {k} (N m)",
                  lambda r, k=k: "" if k not in r[0] else "{rms:.2f}, {rms_long:.2f} (n {n})".format(**r[0][k]))
        for part in ("longitudinal", "load"):
            line_(f"{part} part rms in 0.3-2 / 2-10 / 10-30 / 30-71 Hz",
                  lambda r, part=part: "" if "bands" not in r[0] else " / ".join(f"{b:.2f}" for b in r[0]["bands"][part]))
        line_("R2 longitudinal part on the driven wheels' Fx (difference, sum)",
              lambda r: "" if "r2_long_dfx" not in r[0] else f"{r[0]['r2_long_dfx']:.2f}")


def lag_gen(x, ref, rate, max_ms=300):
    """The lag (ms, positive: x behind ref) and signed correlation at the largest-size correlation within ±max_ms."""
    reach = int(max_ms / 1000 * rate)
    best = (0, 0.0)
    for lag in range(-reach, reach + 1):
        a, b = (x[lag:], ref[: len(ref) - lag]) if lag >= 0 else (x[:lag], ref[-lag:])
        c = float(np.dot(a - a.mean(), b - b.mean()) / (np.linalg.norm(a - a.mean()) * np.linalg.norm(b - b.mean()) + 1e-12))
        if abs(c) > abs(best[1]):
            best = (lag, c)
    return best[0] * 1000 / rate, best[1]


def stage_report(directory, sens_by_car, extra=None):
    """`directory` holds <car>-<stage>-<physics>.trace; `extra` (a folder with <car>-<stage>-experimental.csv from
    `--steer-breakdown`, whose `levers` column is the torque from NGP's front tyres) adds the reference."""
    files = sorted(glob.glob(os.path.join(directory, "*.trace")))
    rows = {}
    labels = {"ngp": "NGP (curve)", "experimental": "exp (curve)", "physical": "physical (line)", "reference": "**exp+tyres (line)**"}
    for f in files:
        m = re.match(r"(.*)-(\d+)-(ngp|experimental|physical)\.trace", os.path.basename(f))
        if not m:
            continue
        car, stage, ph = m.groups()
        sens = next((v for k, v in sens_by_car.items() if car.lower().startswith(k.lower())), 100.0)
        idx = 1 if stage == "504" else 0
        percent = next((v[idx] for k, v in USER_PERCENT.items() if car.startswith(k)), 100.0)
        rows[(car, stage, ph)] = stage_metrics(f, sens, percent=percent if ph == "physical" else None)
        if ph == "experimental" and extra:
            csv = os.path.join(extra, f"{car}-{stage}-experimental.csv")
            if os.path.exists(csv):
                lev = np.genfromtxt(csv, delimiter=",", skip_header=2, usecols=(9,))
                rows[(car, stage, "reference")] = stage_metrics(f, sens, torque=lev, percent=percent)
    order = ["ngp", "experimental", "reference", "physical"]
    for car, stage in sorted({(c, s) for c, s, _ in rows}):
        print(f"\n### stage drive, {car}, RSF {stage}\n")
        phs = [ph for ph in order if (car, stage, ph) in rows]
        print("| metric | " + " | ".join(labels[ph] for ph in phs) + " |")
        print("|---|" + "---|" * len(phs))

        def line_(name, fn):
            print(f"| {name} | " + " | ".join(fn(rows[(car, stage, ph)]) for ph in phs) + " |")

        line_("seconds above 8 m/s, mean speed", lambda r: f"{r['seconds']:.0f} s, {r['vmean']:.1f} m/s")
        line_("force rms / peak", lambda r: f"{r['rms']:.3f} / {r['peak']:.3f}")
        line_("share |force| > 0.95 / > 0.99", lambda r: f"{r['sat95']:.3f} / {r['sat99']:.3f}")
        line_("share of time cornering (|g| > 0.3)", lambda r: f"{r['corner_share']:.3f}")
        line_("mean |force| / |torque| there", lambda r: f"{r['corner_force']:.3f} / {r['corner_torque']:.1f}")
        line_("share cornering with the torque against the turn", lambda r: f"{r['wrong_way']:.3f}")
        for k, (lo, hi) in enumerate([(0.0, 0.1), (0.1, 0.3), (0.3, 0.5), (0.5, 0.8), (0.8, 3.0)]):
            line_(f"mean |torque| at |g| {lo}-{hi} (s)", lambda r, k=k: f"{r['by_g'][k][0]:.1f} ({r['by_g'][k][1]:.0f})")
        line_("force bands <2 / 2-10 / 10-71 Hz (rms)", lambda r: "/".join(f"{b:.3f}" for b in r.get("bands", [float("nan")] * 3)))
        line_("lag behind steering ms (corr)", lambda r: f"{r['lag_steer'][0]:.0f} ({r['lag_steer'][1]:+.2f})" if "lag_steer" in r else "")
        line_("lag behind lateral g ms (corr)", lambda r: f"{r['lag_g'][0]:.0f} ({r['lag_g'][1]:+.2f})" if "lag_g" in r else "")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("out")
    p.add_argument("--stage", action="store_true", help="OUT is a folder of autopilot traces <car>-<stage>-<physics>.trace")
    p.add_argument("--sens", default="Ford_Fiesta=105,VW_Golf=115,Golfours=115", help="the curve's S by car name prefix")
    p.add_argument("--surface", default="tarmac")
    p.add_argument("--plots")
    p.add_argument("--extra", help="with --stage: the folder of `--steer-breakdown` CSVs for the reference")
    p.add_argument("--clarity", metavar="REF", help="with --stage: the clarity report (the reference's car name in OUT, e.g. VW_Gol)")
    p.add_argument("--percent", type=float, help="the sensitivity percentage of the line force (default: the user's per car)")
    a = p.parse_args()
    if a.stage and a.clarity:
        # the reference at the user's percentages for its car (the pack's), our Golf's own 280 / 140 / 280 (2026-12-19)
        ref = next(v for k, v in USER_PERCENT.items() if k.startswith(a.clarity))
        return clarity_report(a.out, a.clarity, {a.clarity: ref, "Golf": (280, 140, 280), "Fiesta": USER_PERCENT["Ford_Fiesta"], "Porsche": USER_PERCENT["Porsche_911_SC_RS"]})
    if a.stage:
        return stage_report(a.out, {k: float(v) for k, v in (x.split("=") for x in a.sens.split(","))}, a.extra)
    files = glob.glob(os.path.join(a.out, "ffb", f"*-{a.surface}-*.csv"))
    cars = sorted({re.match(r"(.*)-(ngp|experimental|physical)-", os.path.basename(f)).group(1) for f in files})
    for car in cars:
        percent = a.percent or next((v[1 if a.surface == "tarmac" else 0] for k, v in USER_PERCENT.items() if car.startswith(k)), 100.0)
        print(f"\n### {car}, {a.surface} (line force at the sensitivity {percent:.0f} % of the car's)\n")

        def get(ph, sch):
            path = os.path.join(a.out, "ffb", f"{car}-{ph}-{a.surface}-{sch}.csv")
            return load(path, percent) if os.path.exists(path) and os.path.getsize(path) > 200 else None

        force_cols = [
            ("NGP (curve)", "ngp", "force"),
            ("exp (curve)", "experimental", "force"),
            ("NGP+tyres (line)", "ngp", "line_tyres"),
            ("**exp+tyres (line) REFERENCE**", "experimental", "line_tyres"),
            ("physical (curve)", "physical", "force"),
            ("**physical (line)**", "physical", "line_torque"),
        ]
        torque_cols = [
            ("NGP", "ngp", "torque"),
            ("exp", "experimental", "torque"),
            ("NGP+tyres", "ngp", "torque_tyres"),
            ("**exp+tyres**", "experimental", "torque_tyres"),
            ("**physical**", "physical", "torque"),
        ]
        fkeys = [
            ("grad", "per 1 % lock, on centre"),
            ("g_slope", "per g, 0.1-0.4 g"),
            ("peak", "peak"),
            ("g_at_peak", "g at the peak"),
            ("alpha_at_peak", "front slip at the peak, deg"),
            ("end", "at the limit's end"),
            ("end_g", "g there"),
            ("end_over_peak", "end / peak"),
            ("min", "lowest"),
            ("sat", "share |.| > 0.95"),
            ("sign_flip", "share negative (g > 0.3)"),
            ("alpha_at_zero", "front slip where it first goes negative, deg"),
            ("rms", "rms"),
        ]

        def table(title, cols, key_list, sch, scale=1.0):
            rows = {}
            for label, ph, col in cols:
                d = get(ph, sch)
                rows[label] = ramp(d, col) if d is not None and np.isfinite(d[col]).any() else None
            print(f"\n{title} ({sch})\n")
            print("| metric | " + " | ".join(c[0] for c in cols) + " |")
            print("|---|" + "---|" * len(cols))
            for key, name in key_list:
                vals = []
                for label, _, _ in cols:
                    r = rows[label]
                    vals.append("" if r is None or key not in r or not np.isfinite(r[key]) else f"{r[key]:.3f}")
                print(f"| {name} | " + " | ".join(vals) + " |")

        for sch in ("ramp60", "ramp100"):
            table("Force the wheel is sent", force_cols, fkeys, sch)
            table("Torque before the curve", torque_cols, fkeys, sch)

        print("\nsine runs, 80 km/h unless slow (rms / peak; lag after the steering and after the lateral g, ms (corr); bands <2 / 2-10 / >10 Hz of the force)\n")
        scols = [force_cols[0], force_cols[1], force_cols[3], force_cols[5]]
        print("| run | " + " | ".join(c[0] for c in scols) + " |")
        print("|---|" + "---|" * len(scols))
        for sch, hz in (("sine05", 0.5), ("sine1", 1), ("sine2", 2), ("sine1big", 1), ("slow05", 0.5)):
            cells = []
            for label, ph, col in scols:
                d = get(ph, sch)
                if d is None or not np.isfinite(d[col]).any() or not len(d["since"]):
                    cells.append("")
                    continue
                dd = dict(d)
                dd["force"] = d[col]
                r = sine(dd, hz)
                b = r["bands"]
                cells.append(
                    f"{r['rms']:.2f} / {r['peak']:.2f}; {r['lag_steer']:.0f} ({r['corr_steer']:+.2f}), {r['lag_g']:.0f} ({r['corr_g']:+.2f}); "
                    f"{b[0]:.2f} / {b[1]:.3f} / {b[2]:.4f}"
                )
            print(f"| {sch} | " + " | ".join(cells) + " |")

        print("\nstandstill (foot brake on; steering still for 5 s, then a full-lock sine at 0.5 Hz)\n")
        print("| force | still rms | still peak | centring at full lock | hf rms (>~10 Hz) | sign reversals (steering crosses zero 7 times) |")
        print("|---|---|---|---|---|---|")
        for label, ph, col in scols:
            d = get(ph, "rest")
            if d is None or not np.isfinite(d[col]).any():
                continue
            dd = dict(d)
            dd["force"] = d[col]
            r = rest(dd)
            print(f"| {label} | {r['still_rms']:.4f} | {r['still_peak']:.4f} | {r['centring']:.3f} | {r['hf']:.4f} | {r['reversals']} |")

        print("\nother runs (rms / peak / share > 0.95, over the run's seconds from 0.3 s)\n")
        print("| run | " + " | ".join(c[0] for c in scols) + " |")
        print("|---|" + "---|" * len(scols))
        for sch in ("step15", "step40", "circle", "brake"):
            cells = []
            for label, ph, col in scols:
                d = get(ph, sch)
                if d is None or not np.isfinite(d[col]).any() or not len(d["since"]):
                    cells.append("")
                    continue
                m = d["since"] > 0.3
                f = d[col][m]
                cells.append(f"{np.sqrt((f**2).mean()):.2f} / {np.abs(f).max():.2f} / {(np.abs(f) > 0.95).mean():.2f}")
            print(f"| {sch} | " + " | ".join(cells) + " |")
        if a.plots:
            plots(a, car, get, force_cols)


def plots(a, car, get, force_cols):
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    os.makedirs(a.plots, exist_ok=True)
    style = {
        "NGP (curve)": ("tab:blue", "-"),
        "exp (curve)": ("tab:cyan", "-"),
        "NGP+tyres (line)": ("tab:purple", ":"),
        "**exp+tyres (line) REFERENCE**": ("black", "-"),
        "physical (curve)": ("tab:olive", "-"),
        "**physical (line)**": ("tab:red", "-"),
    }
    fig, ax = plt.subplots(2, 3, figsize=(18, 9.5))
    for label, ph, col in force_cols:
        d = get(ph, "ramp100")
        if d is None or not np.isfinite(d[col]).any():
            continue
        c, ls = style[label]
        lab = label.replace("**", "")
        g = smooth(d["glat"], 0.25)
        m = d["since"] > 0.5
        f = smooth(d[col], 0.1)[m]
        ax[0, 0].plot(g[m], f, color=c, ls=ls, label=lab)
        ax[0, 1].plot(d["steer"][m] * 100, f, color=c, ls=ls, label=lab)
        al = smooth((d["alpha_l"] + d["alpha_r"]) / 2, 0.25)
        ax[1, 0].plot(al[m], f, color=c, ls=ls, label=lab)
        s = get(ph, "sine1")
        if s is not None and np.isfinite(s[col]).any():
            m2 = (s["since"] > 2) & (s["since"] < 6)
            ax[1, 1].plot(s["since"][m2], s[col][m2], color=c, ls=ls, label=lab)
    for ph, col, c in (("ngp", "torque", "tab:blue"), ("experimental", "torque_tyres", "black"), ("physical", "torque", "tab:red")):
        d = get(ph, "ramp100")
        if d is None:
            continue
        m = d["since"] > 0.5
        ax[0, 2].plot(smooth(d["glat"], 0.25)[m], smooth(d[col], 0.1)[m], color=c, label=f"{ph} {col}")
        seg = 2048
        mm = (d["since"] > 20) & (d["since"] < 50)
        f = d["line_tyres" if ph == "experimental" else "line_torque" if ph == "physical" else "force"][mm]
        w = np.hanning(seg)
        psd = sum(np.abs(np.fft.rfft((f[k : k + seg] - f[k : k + seg].mean()) * w)) ** 2 for k in range(0, len(f) - seg, seg // 2))
        ax[1, 2].loglog(np.fft.rfftfreq(seg, 1 / RATE)[1:], np.sqrt(psd[1:]), color=c, label=ph)
    ax[0, 0].set(xlabel="lateral g (0.25 s mean)", ylabel="force", title=f"{car} ramp 100 km/h, {a.surface}")
    ax[0, 1].set(xlabel="steering, % of lock", ylabel="force")
    ax[0, 2].set(xlabel="lateral g", ylabel="torque before the curve")
    ax[1, 0].set(xlabel="front slip angle, deg (mean of both, 0.25 s)", ylabel="force")
    ax[1, 1].set(xlabel="s", ylabel="force", title="sine 1 Hz, 15 % of lock, 80 km/h")
    ax[1, 2].set(xlabel="Hz", ylabel="force spectrum (arbitrary)", title="ramp 100, 20-50 s: line forces")
    for x in ax.flat:
        x.grid(alpha=0.3, which="both")
        x.legend(fontsize=7)
    fig.tight_layout()
    fig.savefig(os.path.join(a.plots, f"{car}-{a.surface}.png"), dpi=75)
    plt.close(fig)


if __name__ == "__main__":
    sys.exit(main())
