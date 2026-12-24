"""A car's engine as heard, from the simulator's pressure in the exhaust pipe: steepening, the jet's noise, the pipes, the
induction, the valve gear and the cabin. The values are `voices.json`'s, fitted by `fit.py`."""
import numpy as np
from scipy import fft as sfft
import engines, intake, pipes

RATE = 44100
# name: (low, high, log scale, what it is)
VALUES = {
    "steep": (0.15, 1.3, False, "ms a full-load crest gains on its way down the pipe"),
    "lift": (0.12, 0.8, False, "a crest's height off load against on"),
    "hiss": (0.1, 3.0, True, "the exhaust jet's noise, on load"),
    "hiss_off": (0.1, 3.0, True, "and off"),
    "bright": (200, 4000, True, "Hz, how far up the outlet favours higher tones"),
    "absorb": (0.3, 3.0, True, "the silencers' packing against `pipes.LINES`"),
    "draw": (0.02, 3.0, True, "the induction in the car, on load, against the exhaust"),
    "draw_off": (0.01, 0.5, True, "and off"),
    "gear": (0.01, 0.35, True, "the valve gear in the car, on load"),
    "gear_off": (0.01, 0.35, True, "and off"),
    "shell": (400, 8000, True, "Hz, where the body starts to keep sound out"),
    "leak": (0.03, 0.6, True, "what still comes through far above it"),
    "boom": (0.0, 2.0, False, "the cabin's first mode"),
    "panel": (0.0, 2.5, False, "the panels' broad resonance"),
    "panel_hz": (350, 2200, True, "and where it sits"),
}
# The cabin's first mode (Hz), the induction heard outside against the exhaust, the speed's wander (rms share).
FIXED = {
    "golf": dict(boom_hz=115, ext=0.30, wander=0.0035), "a110": dict(boom_hz=135, ext=0.45, wander=0.0045),
    "sierra": dict(boom_hz=110, ext=0.12, wander=0.0040),
    "i3t": dict(boom_hz=115, ext=0.12, wander=0.0035), "i4": dict(boom_hz=115, ext=0.40, wander=0.0035),
    "i4t": dict(boom_hz=110, ext=0.12, wander=0.0035), "boxer4t": dict(boom_hz=110, ext=0.12, wander=0.0045),
    "i5t": dict(boom_hz=110, ext=0.12, wander=0.0040), "i6": dict(boom_hz=120, ext=0.40, wander=0.0035),
    "v8": dict(boom_hz=100, ext=0.25, wander=0.0045),
}


def rms(x):
    return np.sqrt(np.mean(x ** 2)) + 1e-9


def sources(car, on, rpm, raw):
    """What does not depend on the values: one loop's pressure, noises and induction."""
    n = len(raw)
    if "turbo" in engines.CARS[car]:
        # Without the compressor's whistle, which does not follow the crank (the game has its own turbo).
        raw = np.fft.irfft(np.fft.rfft(raw) / (1 + (np.fft.rfftfreq(n, 1 / RATE) / 3000) ** 8), n)
    cycles = int(round(n / RATE * rpm / 120))
    f = np.fft.rfftfreq(n, 1 / RATE)
    rng = np.random.default_rng(rpm + on)
    noise = lambda shape: np.fft.irfft(np.fft.rfft(rng.standard_normal(n)) * shape, n)
    jet = noise((f / 500) / np.sqrt(1 + (f / 500) ** 2) / (1 + (f / 2600) ** 2))
    take = intake.loop(car, rpm, cycles, rpm)
    take = np.interp(np.arange(n) / n, np.arange(len(take)) / len(take), take)
    phase = np.arange(n) / n * cycles
    # Every valve shuts once a cycle.
    shuts = 2 * engines.count(car)
    env = 0.35 + sum(np.exp(-((phase * shuts + k * 0.5) % shuts) / 0.10) * rng.uniform(0.6, 1.1) for k in range(2 * shuts)) * 0.5
    ticks = env * noise((f / 1800) ** 2 / (1 + (f / 1800) ** 2) / (1 + (f / 5200) ** 4))
    # The bare cabin: a short dense room.
    walls = np.random.default_rng(7)
    room = 1 + sum(0.5 * walls.choice((-1, 1)) * 0.75 ** k * np.exp(-2j * np.pi * f * walls.uniform(0.002, 0.022)) for k in range(9))
    return dict(room=room, f=f, raw=raw / np.percentile(np.abs(raw), 99.5), jet=jet / rms(jet), take=take / rms(take), ticks=ticks / rms(ticks))


def heard(car, on, rpm, s, v):
    """The loop outside and in the car, each at rms 1, for the sources `s` and the values `v`."""
    f, n, fixed = s["f"], len(s["raw"]), FIXED[car]
    ahead, back = sfft.rfft, lambda spectrum: sfft.irfft(spectrum, n)
    strength = (0.55 + 0.45 * min(rpm / 6000, 1.2)) * (1.0 if on else v["lift"])
    x = pipes.steepen(s["raw"], v["steep"] * 1e-3 * strength)
    flow = np.abs(back(ahead(x) / (1 + 1j * f / 400))) ** 1.3
    x = x + 0.6 * v["hiss" if on else "hiss_off"] * s["jet"] * (0.25 + flow / flow.mean()) / 1.25 * rms(x)
    grid = np.arange(0, RATE / 2 + 10, 8.0)
    parts = [(a, b, c, d * v["absorb"]) for a, b, c, d in pipes.LINES[car]]
    line = pipes.line(grid, parts, v["bright"])
    line = np.interp(f, grid, line.real) + 1j * np.interp(f, grid, line.imag)
    ex = back(ahead(x) * line)
    ex /= rms(ex)
    ext = ex + fixed["ext"] * (1 if on else 0.12) * s["take"] + 0.02 * s["ticks"]
    # The shell: a shelf, the air's first mode, the panels.
    shelf = v["leak"] + (1 - v["leak"]) / (1 + (f / v["shell"]) ** 2)
    boom = 1 + v["boom"] / (1 + ((f - fixed["boom_hz"]) / 35) ** 2)
    panel = 1 + v["panel"] / (1 + (np.log2(np.maximum(f, 1) / v["panel_hz"]) / 0.6) ** 2)
    inside = back(ahead(ex + v["draw" if on else "draw_off"] * s["take"]) * shelf * boom * panel * s["room"])
    inside = inside / rms(inside) + v["gear" if on else "gear_off"] * s["ticks"]
    return ext / rms(ext), inside / rms(inside)
