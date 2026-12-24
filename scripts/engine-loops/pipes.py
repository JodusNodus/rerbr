"""An exhaust line's impulse response from its dimensions: plane waves through pipes and silencers (four-pole
matrices), an open tailpipe's radiation, and the ground's reflection. Ours; no recording in it."""
import numpy as np

RATE = 44100


def duct(f, length, d, c, absorb=0.0):
    """A pipe's four-pole matrix: `d` its bore, `c` the sound's speed in its gas, `absorb` dB per metre at 1 kHz of a
    perforated core in packing (rising from 150 Hz, flat past 2 kHz)."""
    s, rho = np.pi * d * d / 4, 1.2 * (343 / c) ** 2
    loss = 9e-5 * np.sqrt(f) / (d / 2) + absorb / 8.686 * np.clip(f / 1000, 0, 2) ** 0.8 * (f > 0)
    k = 2 * np.pi * f / c - 1j * loss
    z = rho * c / s
    return np.array([[np.cos(k * length), 1j * z * np.sin(k * length)], [1j / z * np.sin(k * length), np.cos(k * length)]]), z


def line(f, parts, bright=900, ground=0.5, height=0.3, away=2.5):
    """`parts`: (length, bore, c, absorb) from the collector to the tail: the pressure `away` metres behind over the
    collector's, at the frequencies `f`. `bright`, Hz: how far up the outlet favours the higher tones."""
    f = np.maximum(f, 1.0)
    total, first, last = None, None, None
    for length, d, c, absorb in parts:
        m, z = duct(f, length, d, c, absorb)
        total = m if total is None else np.einsum("ijk,jlk->ilk", total, m)
        first, last = (z if first is None else first), (d, c, z)
    d, c, z = last
    ka = 2 * np.pi * f / c * d / 2
    tail = z * (np.minimum(ka * ka / 4, 1) + 1j * 0.61 * ka / (1 + ka * ka))
    (a, b), (cc, dd) = total
    into = (a * tail + b) / (cc * tail + dd)
    # The valves and the primaries take back most of what returns.
    flow = 2 * first / (first + into) / (cc * tail + dd)
    # A small source radiates its flow's change; past ka 1 the pipe beams away from the listener.
    p = 1j * f / bright * flow / np.sqrt(1 + (f / bright) ** 2) / np.sqrt(1 + (f / 4500) ** 4)
    late = (np.hypot(away, 2 * height) - away) / 343
    return p * (1 + ground * np.exp(-2j * np.pi * f * late))


def wander(x, share, rng):
    """`x` with its speed never quite steady, seamless: `share` rms, slower than 9 Hz."""
    n = len(x)
    f = np.fft.rfftfreq(n, 1 / RATE)
    drift = np.fft.irfft(np.fft.rfft(rng.standard_normal(n)) * ((f > 0) & (f < 9)), n)
    late = np.cumsum(drift / np.sqrt(np.mean(drift ** 2)) * share)
    late -= np.linspace(late[0], late[-1], n)
    return np.interp((np.arange(n) + late) % n, np.arange(n + 1), np.append(x, x[0]))


def steepen(x, seconds):
    """A strong wave's crests outrun its troughs: `x` (its peak near 1) after a pipe where a crest gains `seconds`."""
    n = len(x)
    at = np.arange(n, dtype=float)
    # Where each sample arrives; past the shock the later arrival wins, so the front stays single and steep.
    arrive = np.maximum.accumulate(np.concatenate([at - n - seconds * RATE * x, at - seconds * RATE * x, at + n - seconds * RATE * x]))
    return np.interp(at, arrive + 1e-6 * np.arange(3 * n), np.tile(x, 3))


# The collector (or the turbine) to the tail. Lengths and bores are guesses at the class's usual parts (sources.md has none): the Golf's long line under the car
# with a resonator and a rear box, the A110's one short box behind the engine, the Sierra's wide pipe to one box at the tail.
LINES = {
    "golf": [(0.9, 0.055, 560, 0), (0.30, 0.056, 520, 12), (1.6, 0.055, 490, 0), (0.40, 0.058, 460, 16), (0.35, 0.055, 450, 0)],
    "a110": [(0.35, 0.052, 580, 0), (0.40, 0.056, 540, 12), (0.35, 0.050, 520, 0)],
    "sierra": [(0.8, 0.076, 540, 0), (2.2, 0.076, 500, 0), (0.55, 0.080, 470, 14), (0.4, 0.076, 460, 0)],
    # The default banks': a rally car's one or two silencers.
    "i3t": [(0.7, 0.063, 530, 0), (0.30, 0.066, 500, 12), (1.6, 0.063, 480, 0), (0.45, 0.066, 460, 16), (0.3, 0.063, 450, 0)],
    "i4": [(0.8, 0.063, 560, 0), (0.35, 0.065, 520, 12), (1.5, 0.063, 490, 0), (0.45, 0.066, 460, 14), (0.3, 0.063, 450, 0)],
    "i4t": [(0.7, 0.076, 540, 0), (1.9, 0.076, 500, 0), (0.55, 0.080, 470, 14), (0.4, 0.076, 460, 0)],
    "boxer4t": [(0.6, 0.073, 540, 0), (2.1, 0.073, 500, 0), (0.50, 0.078, 470, 14), (0.4, 0.073, 460, 0)],
    "i5t": [(0.6, 0.076, 540, 0), (1.7, 0.076, 500, 0), (0.45, 0.080, 470, 12), (0.4, 0.076, 460, 0)],
    "i6": [(0.40, 0.060, 580, 0), (0.45, 0.066, 540, 12), (0.40, 0.060, 520, 0)],
    "v8": [(1.0, 0.063, 560, 0), (0.45, 0.066, 520, 12), (1.3, 0.063, 490, 0), (0.3, 0.063, 470, 0)],
}
