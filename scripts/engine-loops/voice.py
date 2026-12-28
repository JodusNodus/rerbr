"""A car's engine as heard, from the simulator's pressure in the exhaust pipe: steepening, the jet's noise, the pipes, the
induction, the valve gear, a Roots blower, and what the air and the body leave of them. The values are `voice.json`'s, fitted by
`fit.py`."""
import numpy as np
from scipy import fft as sfft
import engines, intake, pipes

RATE = 44100
PULSED = 5  # of `parts`: the exhaust and its swells, not the noises
THIRDS = 1000 * 2.0 ** (np.arange(-13, 10) / 3)  # Hz, a colour's points, 50 Hz to 8 kHz

# voice.json: steep: ms a full-load crest gains on its way down the pipe; lift: a crest's height off load against on; pulse: the
# exhaust pulse's own shape, dB at the firing's harmonics 1 to 8, on and off load (none: as simulated); and for
# `outside` and `inside` the car: uneven: how much more some cylinders are heard there than others, the exhaust's swell once and
# twice a cycle (cosine and sine of each); jet, draw, gear, on and off load: the exhaust jet's noise, the induction and the valve
# gear in dB against the exhaust's own; colour: dB at `THIRDS`, what the air and the body do.


def rms(x):
    return np.sqrt(np.mean(x ** 2)) + 1e-9


def sources(car, on, rpm, raw):
    """What does not depend on the values: one loop's pressure, noises and induction."""
    n = len(raw)
    if "turbo" in car["engine"]:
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


def exhaust(car, on, rpm, s, v):
    """The steepened pressure at the pipe's end and its jet's noise, for the strength of the load."""
    strength = (0.55 + 0.45 * min(rpm / 6000, 1.2)) * (1.0 if on else v["lift"])
    x = pipes.steepen(s["raw"], v["steep"] * 1e-3 * strength)
    flow = np.abs(sfft.irfft(sfft.rfft(x) / (1 + 1j * s["f"] / 400), len(x))) ** 1.3
    return x, s["jet"] * (0.25 + flow / flow.mean()) / 1.25 * rms(x)


def line(car, f):
    grid = np.arange(0, RATE / 2 + 10, 8.0)
    h = pipes.line(grid, car["exhaust"]["line"])
    return np.interp(f, grid, h.real) + 1j * np.interp(f, grid, h.imag)


def parts(car, on, rpm, s, v):
    """The spectra a voice mixes: the exhaust at rms 1, it again swelling once and twice a cycle (cosine and sine of each), its jet,
    and at rms 1 the induction and the valve gear."""
    x, jet = exhaust(car, on, rpm, s, v)
    n, pipe = len(x), line(car, s["f"])
    share = pipe / rms(sfft.irfft(sfft.rfft(x) * pipe, n))
    cycle = 2 * np.pi * np.arange(n) / n * round(n / RATE * rpm / 120)
    swells = [x * wave(k * cycle) for k in (1, 2) for wave in (np.cos, np.sin)]
    return np.stack([sfft.rfft(y) * share for y in (x, *swells, jet)] + [sfft.rfft(s["take"]), sfft.rfft(s["ticks"])])


def blower(car, rpm, n, levels):
    """A Roots blower's pulses: harmonics of its rotors' half turn, `levels` in dB against a sound at rms 1."""
    own = car["blower"]
    turns = round(own["lobes"] * own["ratio"] * rpm / 60 * n / RATE)
    at = np.arange(n) / n * turns
    phase = np.random.default_rng(3).uniform(0, 1, len(levels))
    return sum(2 ** 0.5 * 10 ** (db / 20) * np.sin(2 * np.pi * (k * at + p)) for k, (db, p) in enumerate(zip(levels, phase), 1))


def shaped(harmonic, pulse):
    """A `pulse` as gains at the firing's `harmonic`s, whole or between."""
    return 10 ** (np.interp(harmonic, np.arange(1, len(pulse) + 1), pulse) / 20)


def coloured(f, colour):
    """A `colour` as gains at the frequencies `f`; what is under its first point, which no recording shows, fades."""
    return 10 ** (np.interp(np.log2(np.maximum(f, 1)), np.log2(THIRDS), colour) / 20) / (1 + (38 / np.maximum(f, 1)) ** 4)


def heard(car, on, rpm, s, v):
    """The loop outside and in the car, each at rms 1, for the sources `s` and the values `v`."""
    n, load, spectra, out = len(s["raw"]), 0 if on else 1, parts(car, on, rpm, s, v), []
    if "pulse" in v:
        spectra[:PULSED] *= shaped(s["f"] / rpm * 120 / engines.count(car), v["pulse"][load])
    for name in ("outside", "inside"):
        w = v[name]
        gains = np.array([1, *w["uneven"], *(10 ** (w[source][load] / 20) for source in ("jet", "draw", "gear"))])
        x = sfft.irfft(gains @ spectra * coloured(s["f"], w["colour"]) * (s["room"] if name == "inside" else 1), n)
        x /= rms(x)
        if "blower" in car:
            x += blower(car, rpm, n, car["blower"][name][load])
        out.append(x / rms(x))
    return tuple(out)
