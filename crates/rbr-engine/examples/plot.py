"""Plots of examples/curves.rs's CSVs.

python3 -I plot.py DIR [car:litres ...]: a panel sheet per car, DIR/<car>.png.
python3 -I plot.py --guide DIR docs/images/engine-model/tip-in.png: the figure of docs/experimental-physics.md, from the
sample cars' CSVs. Draw it again when the engine changes. Both need matplotlib.
"""
import csv, sys, os, collections
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

# rF2 SkipBarber 2.0 L coast torque (rF2 engine.ini doc), N·m at rpm.
RF2 = [(2000, -20.8), (4000, -29.9), (6000, -40.7), (8000, -52.6)]
def per_car(d, litres):
    for f in sorted(os.listdir(d)):
        if not f.endswith("_steady.csv"):
            continue
        car = f[: -len("_steady.csv")]
        st = list(csv.DictReader(open(os.path.join(d, f))))
        tr = list(csv.DictReader(open(os.path.join(d, car + "_transients.csv"))))
        by = collections.defaultdict(list)
        for r in tr:
            by[r["scenario"]].append(r)
        fig, axes = plt.subplots(3, 4, figsize=(24, 14))
        ax = axes[0][0]
        pedals = sorted({float(r["pedal"]) for r in st})
        for p in pedals:
            rows = [r for r in st if float(r["pedal"]) == p]
            x = [float(r["rpm"]) for r in rows]
            l, = ax.plot(x, [float(r["torque"]) for r in rows], label=f"{p:.1f}")
            if p in (0.0, 1.0):
                ax.plot(x, [float(r["ngp"]) for r in rows], "--", color=l.get_color())
        ax.axhline(0, color="k", lw=0.5)
        ax.set_title(f"{car}: steady net torque by pedal (NGP dashed at 0 and 1)")
        ax.set_xlabel("rpm"); ax.set_ylabel("N·m"); ax.legend(fontsize=7, ncol=2)
        ax = axes[0][1]
        rows = [r for r in st if float(r["pedal"]) == 0.0]
        x = [float(r["rpm"]) for r in rows]
        ax.plot(x, [float(r["torque"]) for r in rows], label="model, pedal 0")
        ax.plot(x, [float(r["ngp"]) for r in rows], "--", label="NGP line B")
        if car in litres:
            s = float(litres[car]) / 2.0
            ax.plot([a for a, _ in RF2], [b * s for _, b in RF2], "o-", label=f"rF2 SkipBarber ×{s:.2f}")
        ax.set_title("closed throttle"); ax.set_xlabel("rpm"); ax.set_ylabel("N·m"); ax.legend(fontsize=8)
        panels = [k for k in by]
        for i, name in enumerate(panels[:10]):
            ax = axes[(i + 2) // 4][(i + 2) % 4]
            rows = by[name]
            t = [float(r["time"]) for r in rows]
            ax.plot(t, [float(r["torque"]) for r in rows], label="torque N·m")
            ax.plot(t, [float(r["rpm"]) / 20 for r in rows], label="rpm/20")
            ax.plot(t, [float(r["manifold"]) / 1000 for r in rows], label="MAP kPa")
            if any(float(r["turbo"]) > 0 for r in rows):
                ax.plot(t, [float(r["boost"]) / 1000 for r in rows], label="boost kPa")
                ax.plot(t, [float(r["turbo"]) / 100 for r in rows], label="turbo rad/s /100")
            ax.plot(t, [float(r["pedal"]) * 100 for r in rows], ":", label="pedal %")
            ax.plot(t, [float(r["cut"]) * 100 for r in rows], ":", label="cut %")
            if any(r["anti_lag"] == "1" for r in rows):
                ax.plot(t, [float(r["anti_lag"]) * 50 for r in rows], ":", label="ALS")
            ax.set_title(name); ax.set_xlabel("s"); ax.legend(fontsize=7)
        fig.tight_layout()
        fig.savefig(os.path.join(d, car + ".png"), dpi=70)
        print(os.path.join(d, car + ".png"))


# ---- The figure of docs/experimental-physics.md, from the sample cars' CSVs. ----


def load(d, car):
    scenarios = collections.defaultdict(list)
    for r in csv.DictReader(open(os.path.join(d, car + "_transients.csv"))):
        scenarios[r["scenario"]].append((float(r["time"]), float(r["torque"])))
    p = {"knots": []}
    for r in csv.reader(open(os.path.join(d, car + "_params.csv"))):
        if r[0] == "knot":
            p["knots"].append((float(r[1]), float(r[2])))
        elif r[0] != "key":
            p[r[0]] = float(r[1])
    return scenarios, p


def table(p, rpm):
    k = p["knots"]
    if rpm <= k[0][0]:
        return k[0][1]
    for (a, ya), (b, yb) in zip(k, k[1:]):
        if rpm <= b:
            return ya + (yb - ya) * (rpm - a) / (b - a) if b > a else yb
    return k[-1][1]


def ngp(p, rpm, pedal):
    """NGP's torque between idle and the limit: (1 − t)·B + t·V."""
    b = -rpm / p["rev_limit"] * p["brake"] * p["max_torque"]
    return (1.0 - pedal) * b + pedal * table(p, rpm) * p["max_torque"]


def tip_in(d, out):
    """The pedal to the floor at a held speed: ours, and NGP's, which jumps."""
    plt.rcParams.update({"font.size": 9, "axes.spines.top": False, "axes.spines.right": False})
    panels = [("na", "tip-in 5000", 5000, "No turbo"), ("turbo", "tip-in 5000", 5000, "Turbo"),
              ("turbo", "tip-in 3000", 3000, "Turbo"), ("turbo", "spool 2500", 2500, "Turbo")]
    fig, axes = plt.subplots(1, len(panels), figsize=(11, 3.6), sharey=True)
    for ax, (car, scenario, rpm, name) in zip(axes, panels):
        scenarios, p = load(d, car)
        rows = [(t - 1.0, q) for t, q in scenarios[scenario] if 0.75 <= t < 3.0]
        ax.plot([t for t, _ in rows], [q for _, q in rows], color="#1f77b4" if car == "na" else "#d62728", label="Physical")
        ax.plot([t for t, _ in rows], [ngp(p, rpm, float(t >= 0.0)) for t, _ in rows], "--", color="#555555", label="NGP")
        ax.set_xlabel("seconds after the pedal goes down")
        ax.set_title(f"{name}, {rpm} rpm", fontsize=10)
        ax.grid(alpha=0.3)
        ax.legend(fontsize=7, loc="lower right")
    axes[0].set_ylabel("torque, N·m")
    fig.tight_layout()
    fig.savefig(out, dpi=100)


if __name__ == "__main__":
    if sys.argv[1] == "--guide":
        tip_in(sys.argv[2], sys.argv[3])
    else:
        per_car(sys.argv[1], dict(a.split(":") for a in sys.argv[2:]))
