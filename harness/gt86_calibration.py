"""Estimate four inputs of `gt86_replay.py`'s calibrated car from the logs, without using yaw error.

- Steering: the median effective ratio over 18 sessions before the scored ones (2025-03 to 2025-05) is 15.12, middle half
  14.87 to 15.56. It includes tyre scrub and steering geometry; no column stiffness or steering delay can be told apart.
- Lift at 100 km/h: 33 N in front and 63 behind over 14 flying laps at Fuji (odd laps 30/61, even 36/66), from the damper
  travel of the log `fuji_a_2248.csv` in https://github.com/m3rlin45/libxrk's test data.
- Front share of the load transfer: 0.61 from that log's pots and roll gyro, 0.60 to 0.62 over filters and laps. The gyro's scale
  is the yaw gyro's, a guess: 0.80 and 1.0 for its 0.877 move it to 0.59 and 0.66.
- Gear reports: engine and driven wheels agree a median 0.46 s before the logger names a higher gear (1,677 changes) and
  0.56 s before a lower one (1,200).

    python3 harness/gt86_calibration.py  # NumPy, DuckDB and SciPy
"""
import argparse
from pathlib import Path

import numpy as np

import gt86_replay as gt


def steering_ratio(s):
    """Effective handwheel to bicycle ratio from the two freely rolling front wheels at walking speed."""
    left, right = (s[f"wheel_speed_f{side}_kmh"] / 3.6 for side in "lr")
    speed = (left + right) / 2
    angle = s["steer"]
    slow = abs(np.gradient(angle, s["t"])) < np.radians(20)
    straight = slow & (speed > 10) & (s["brake"] < .01) & (abs(angle) < np.radians(3)) & (left > 0)
    turn = slow & (speed > 3) & (speed < 6) & (s["brake"] < .02) & (abs(np.gradient(s["v"], s["t"])) < 1.6)
    turn &= (abs(angle) > np.radians(60)) & (abs(angle) < np.radians(200))
    if straight.sum() < 20 or turn.sum() < 20:
        return None
    # Cancel the difference in rolling radii on the straights. Front wheel speeds squared
    # scale with (radius ± half track)² + wheelbase². Solve for wheelbase / radius.
    a = left[turn] * np.median(right[straight] / left[straight])
    b = right[turn]
    d = (a**2 - b**2) / (a**2 + b**2)
    p = gt.FIXED["track"][0] / (2 * gt.FIXED["wheelbase"])
    valid = (d * angle[turn] > 0) & ((1 + p*p) * d*d < p*p)
    if valid.sum() < 20:
        return None
    d = d[valid]
    delta = np.arctan(d / (p + np.sqrt(p*p - (1 + p*p) * d*d)))
    return np.median(angle[turn][valid] / delta)


def lift(path):
    """Equivalent front and rear downforce at 100 km/h from smooth straights on the Fuji damper log."""
    from scipy.signal import butter, sosfiltfilt

    marks, data = gt.fuji_channels(path, "Time", "GPS Speed", "InlineAcc", "LateralAcc", "VerticalAcc",
                                  "LF Shock Pot", "RF Shock Pot", "LR Shock Pot", "RR Shock Pot")
    lap = np.searchsorted(marks, data[0])
    hz = 20
    speed, longitudinal, lateral, vertical = sosfiltfilt(butter(2, 1.3, fs=hz, output="sos"), data[1:5])
    pots = sosfiltfilt(butter(2, 2., fs=hz, output="sos"), data[5:])
    p = gt.values({})
    travel = pots.T.reshape(-1, 2, 2).mean(axis=2) / p["damper_per_wheel"] / 1000
    # The final marker is the recording end. Drop both the out lap and the in lap.
    mask = (lap > 0) & (lap < len(marks) - 1) & (speed > 36) & (abs(lateral) < .15)
    mask &= (abs(np.gradient(longitudinal) * hz) < .5) & (abs(np.gradient(lateral) * hz) < .5)
    # Pitch follows tyre thrust, including the part overcoming drag at the centre of gravity.
    aero = p["aero"]
    drag = .5 * 1.225 * aero["drag_coefficient"] * aero["frontal_area"] * (speed / 3.6)**2
    thrust = longitudinal + drag / (p["mass"] * gt.G)
    x = np.column_stack((np.ones_like(speed), (speed / 100)**2, thrust, lateral, lateral**2, vertical))
    for label, select in (("odd", lap % 2 == 1), ("even", lap % 2 == 0), ("all", mask)):
        use = mask & select
        compression = np.linalg.lstsq(x[use], travel[use], rcond=None)[0][1]
        yield label, 2 * compression * [p["spring_front"], p["spring_rear"]]


def tyre_lean(path, scale):
    """Each axle's lean on its tyres (deg per g), from the same log's roll gyro of this `scale` less the body's lean on the pots, and
    the front's share of the load transfer if all four tyres are as stiff. What the road leans by is taken out place by place."""
    from scipy.signal import butter, sosfiltfilt
    from scipy.spatial import cKDTree

    marks, (t, speed, lateral, rolling, yawing, lat, lon, *pots) = gt.fuji_channels(
        path, "Time", "GPS Speed", "LateralAcc", "RollRate", "YawRate", "GPS Latitude", "GPS Longitude",
        "LF Shock Pot", "RF Shock Pot", "LR Shock Pot", "RR Shock Pot")
    smooth = lambda x: sosfiltfilt(butter(2, 1., fs=20, output="sos"), x)
    now = lambda x: np.interp(t + .08, t, x)  # the GPS is late
    at, v = np.c_[now(lon) * np.cos(np.radians(lat[0])), now(lat)] * 111_320, now(speed) / 3.6
    lap = np.searchsorted(marks, t)
    line = at[lap == 5]
    along = np.r_[0, np.cumsum(np.hypot(*np.diff(line, axis=0).T))]
    line = np.c_[[np.interp(np.arange(0, along[-1], 5.), along, x) for x in line.T]].T
    off, place = cKDTree(line).query(at)
    use = (v > 12) & (lap > 0) & (lap < len(marks) - 1) & (off < 12)
    place, seen = place[use], np.maximum(np.bincount(place[use]), 1)

    def by_place(x):  # the road's bank per metre is the same each lap
        x = x[use] / v[use]
        return x - (np.bincount(place, x) / seen)[place]

    p = gt.values({})
    causes = np.column_stack([by_place(x) for x in (np.gradient(smooth(lateral), t), smooth(yawing), np.ones_like(t))])
    leans = []
    for left, right, ratio, track in zip(pots[::2], pots[1::2], p["damper_per_wheel"], p["track"]):
        body = np.degrees(np.arctan((left - right) / 1000 / ratio / track))
        rest = by_place(-smooth(rolling) / scale - np.gradient(smooth(body), t))
        kept = np.ones(len(rest), bool)
        for _ in range(4):
            fit = np.linalg.lstsq(causes[kept], rest[kept], rcond=None)[0]
            error = np.abs(rest - causes @ fit)
            kept = error < 6 * np.median(error)
        leans.append(fit[0])
    front, rear = leans * np.square(p["track"])
    return *leans, front / (front + rear)


def gear_delays(s):
    """Time at the new ratio before the logger names it. Rear wheel speed includes driven slip."""
    t, rpm, gear = s["t"], s["engine_rpm"], s["gear"].astype(int)
    speed = (s["wheel_speed_rl_kmh"] + s["wheel_speed_rr_kmh"]) / 7.2
    ratios = np.array([0., *gt.FIXED["gears"]["gear_ratios"]])
    # Infer the conversion from logged road speed to shaft rpm in engaged gears. This
    # absorbs the wheel-speed channel's nominal tyre radius and the actual final drive.
    use = (s["v"] > 15) & (gear > 0) & (gear < len(ratios)) & (rpm > 2000) & (speed > 5)
    if not use.any():
        return
    scale = np.median(rpm[use] / (speed[use] * ratios[gear[use]]))
    for a, b in gt.shift_gaps(gear):
        step = gear[b] - gear[a - 1]
        if abs(step) != 1 or gear[b] >= len(ratios) or t[b] - t[a] > 3 or s["v"][b] < 15:
            continue
        target = speed[a:b+1] * ratios[gear[b]] * scale
        bad = np.flatnonzero(abs(rpm[a:b+1] - target) > .022 * target)
        start = min(b, a + bad[-1] + 1) if len(bad) else a
        yield step, t[b] - t[start]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--logs", type=Path, default=gt.LOGS)
    parser.add_argument("--fuji", type=Path)
    args = parser.parse_args()
    logs = gt.sessions(args.logs, "2025-03-01", "2025-05-31", 1.2, extra=("wheel_speed_fl_kmh", "wheel_speed_fr_kmh"))
    ratios = [r for s in logs if (r := steering_ratio(s)) is not None]
    if not ratios:
        parser.error("no qualifying low-speed turns")
    lo, mid, hi = np.percentile(ratios, [25, 50, 75])
    print(f"Effective steering ratio over {len(ratios)} sessions {mid:.2f} (middle half {lo:.2f}–{hi:.2f})")
    fuji = args.fuji or args.logs.parent / "libxrk-toyota-86-fuji-2025/fuji_a_2248.csv"
    for laps, (front, rear) in lift(fuji):
        print(f"Fuji {laps:4s} laps at 100 km/h   front {front:+.1f} N   rear {rear:+.1f} N")
    for scale in (.8, .877, 1.):
        front, rear, share = tyre_lean(fuji, scale)
        print(f"Lean on the tyres, gyro scale {scale:<5}  front {front:.2f}   rear {rear:.2f} deg/g   front's share of the transfer {share:.3f}")

    channels = ("engine_rpm", "wheel_speed_rl_kmh", "wheel_speed_rr_kmh")
    logs = gt.sessions(args.logs, min(gt.DEVELOPMENT), max(gt.DEVELOPMENT), 1.2, extra=channels)
    delays = [change for s in logs if s["id"][:10] in gt.DEVELOPMENT for change in gear_delays(s)]
    for sign, label in ((1, "up"), (-1, "down")):
        subset = [d for step, d in delays if step == sign]
        if subset:
            print(f"Median gear reporting delay after synchronisation   {len(subset)} {label}shifts {np.median(subset):.2f} s")


if __name__ == "__main__":
    main()
