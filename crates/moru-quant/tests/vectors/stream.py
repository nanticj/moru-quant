#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Generate the streaming-indicator reference vectors in this directory.

Every value is computed in arbitrary-precision decimal arithmetic (Python
standard library only), independently of the Rust implementation:

- EWMA volatility over irregular steps: r = ln(P_t / P_t-1),
  v_t = v_t-1 + (1 - 2^(-dt/h)) (r^2 / dt - v_t-1), seeded with the first
  r^2 / dt; the value is sqrt(v_t);
- EMA as the explicit weighted sum
  EMA_t = (1 - a)^t x_0 + sum_{k=1..t} a (1 - a)^(t - k) x_k,
  not the recursion the Rust code runs;
- rolling statistics from each full window's values directly: sum, mean,
  sample standard deviation sqrt(sum (x - mean)^2 / (n - 1)) and the
  z-score (x_newest - mean) / sd, not the running shifted sums the Rust
  code keeps;
- time-window sums and means from each window's values directly: the
  observations at times s with t - s < span, not the running sums the
  Rust code keeps.

Inputs are made-up, drawn with Python's `random` and basic arithmetic only,
so they do not depend on the platform's libm; each is written exactly
(repr round-trips binary64). Run from the repository root with
`just vectors`, or directly:

    uv run crates/moru-quant/tests/vectors/stream.py
"""

import decimal
import os
import random
from decimal import Decimal as D

WORKING_DIGITS = 60
OUTPUT_DIGITS = 25
SEED = 20261214

decimal.getcontext().prec = WORKING_DIGITS


def fmt(v):
    if v == 0:
        return "0"
    return format(+v, f".{OUTPUT_DIGITS - 1}e")


def walk(rng, n, start, step_low, step_high, move):
    """Times with random integer steps and prices of a multiplicative walk."""
    time, price, out = rng.randint(-(10**6), 10**6), start, []
    for _ in range(n):
        out.append((time, price))
        time += rng.randint(step_low, step_high)
        price *= 1.0 + move * (rng.random() - 0.5)
    return out


def ewma_series(rng):
    return [
        ("irregular", 30, walk(rng, 300, 100.0, 1, 20, 0.02)),
        ("regular", 10, walk(rng, 200, 50.0, 1, 1, 0.01)),
        ("constant", 7, [(t, 100.0) for t in range(0, 50, 3)]),
        ("long_steps", 5, walk(rng, 40, 1.0, 1, 10**12, 0.5)),
        ("short_half_life", 1, walk(rng, 60, 3.0, 1, 4, 0.05)),
    ]


def ewma_reference(half_life, observations):
    out, variance, previous = [], None, None
    for time, price in observations:
        if previous is None:
            out.append(None)
        else:
            dt = D(time - previous[0])
            r = (D(price) / D(previous[1])).ln()
            rate = r * r / dt
            weight = 1 - D(2) ** (-dt / D(half_life))
            variance = (
                rate if variance is None else variance + weight * (rate - variance)
            )
            out.append(variance.sqrt())
        previous = (time, price)
    return out


def ema_series(rng):
    return [
        ("tenth", 0.1, [100.0 + rng.random() for _ in range(200)]),
        ("one", 1.0, [rng.random() - 0.5 for _ in range(20)]),
        ("slow", 0.001, [1e6 * (rng.random() - 0.5) for _ in range(300)]),
        ("span_20", 2.0 / 21.0, [rng.random() for _ in range(100)]),
    ]


def power(base, exponent):
    # Decimal raises on 0 ** 0, which the weights need as 1 (alpha = 1).
    return D(1) if exponent == 0 else base**exponent


def ema_reference(alpha, values):
    a, out = D(alpha), []
    for t in range(len(values)):
        total = power(1 - a, t) * D(values[0])
        for k in range(1, t + 1):
            total += a * power(1 - a, t - k) * D(values[k])
        out.append(total)
    return out


def spikes(rng):
    out = []
    for t in range(300):
        if t % 37 == 5:
            out.append(rng.random() * 1e20)
        elif t % 11 == 3:
            out.append(rng.random() * 1e12)
        else:
            out.append(100.0 + rng.random())
    return out


def rolling_series(rng):
    drift, level = [], 100.0
    for _ in range(400):
        level += 2.0 + rng.random()
        drift.append(level + rng.random() - 0.5)
    return [
        ("drift", 20, drift),
        ("pair", 2, [rng.random() * 10 - 5 for _ in range(30)]),
        ("constant", 5, [3.25] * 12),
        ("wide", 50, [1e3 * (rng.random() - 0.5) for _ in range(200)]),
        # Far from zero, close together: the variance survives only with a
        # shift near the values.
        ("offset", 10, [1e8 + rng.random() for _ in range(60)]),
        # One outlier first, then a small series: the outlier must not
        # stay the shift once it has left the window.
        ("jump", 10, [1e8] + [0.01 * rng.random() for _ in range(59)]),
        # A long window whose outlier is written as the buffer wraps, so it
        # becomes the shift: the sum must still be accurate to Σ|x|·eps.
        (
            "long_jump",
            1000,
            [1e-3 * rng.random() for _ in range(999)]
            + [1e8 + 0.123456789]
            + [1e-3 * rng.random() for _ in range(1100)],
        ),
        # Two outliers leave between recomputations: the sum of squares
        # must not keep their rounding error.
        ("outliers", 4, [1.3e20, 1.7e20, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]),
        ("spikes", 20, spikes(rng)),
    ]


def rolling_reference(window, values):
    out = []
    for t in range(len(values)):
        if t + 1 < window:
            out.append("none")
            continue
        xs = [D(x) for x in values[t + 1 - window : t + 1]]
        total = sum(xs)
        mean = total / window
        sd = (sum((x - mean) ** 2 for x in xs) / (window - 1)).sqrt()
        z = "none" if sd == 0 else fmt((xs[-1] - mean) / sd)
        out.append(f"{fmt(total)} {fmt(mean)} {fmt(sd)} {z}")
    return out


def time_window_series(rng):
    def ticks(n, low, high, value):
        t, out = 0, []
        for _ in range(n):
            t += rng.randint(low, high)
            out.append((t, value()))
        return out

    def spiky():
        u = rng.random()
        if u < 0.1:
            return rng.random() * 1e30
        if u < 0.15:
            return -rng.random() * 1e12
        return 100.0 + rng.random()

    return [
        ("irregular", 100, ticks(300, 1, 40, lambda: 50 + 10 * rng.random())),
        ("unit_span", 1, ticks(30, 1, 3, lambda: rng.random() - 0.5)),
        ("dense", 10, ticks(200, 1, 1, lambda: 1e8 + rng.random())),
        ("spikes", 50, ticks(400, 1, 9, spiky)),
        (
            "boundary",
            10,
            [
                (0, 1.0),
                (4, 2.0),
                (9, 3.0),
                (10, 4.0),
                (19, 5.0),
                (20, 6.0),
                (30, 7.0),
                (31, 8.0),
            ],
        ),
        (
            "long_gap",
            5,
            [(t * 10**12 + k, rng.random()) for t in range(4) for k in range(3)],
        ),
    ]


def time_window_reference(span, observations):
    out = []
    for i, (t, _) in enumerate(observations):
        xs = [D(x) for s, x in observations[: i + 1] if t - s < span]
        total = sum(xs)
        out.append(f"{fmt(total)} {fmt(total / len(xs))} {len(xs)}")
    return out


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    rng = random.Random(SEED)
    with open(os.path.join(here, "stream.txt"), "w") as out:
        out.write(
            "# stream references; generated by stream.py in this directory\n"
            "# (decimal arithmetic).\n"
            "# ewma <name> <half_life> <time> <price> <volatility|none>\n"
            "# ema <name> <alpha> <observation> <average>\n"
            "# rolling <name> <window> <observation> <sum mean sd z|none>\n"
            "# time_window <name> <span> <time> <observation> <sum mean count>\n"
        )
        for name, half_life, observations in ewma_series(rng):
            expected = ewma_reference(half_life, observations)
            out.writelines(
                f"ewma {name} {half_life} {t} {p!r} {'none' if e is None else fmt(e)}\n"
                for (t, p), e in zip(observations, expected)
            )
        for name, alpha, values in ema_series(rng):
            out.writelines(
                f"ema {name} {alpha!r} {x!r} {fmt(e)}\n"
                for x, e in zip(values, ema_reference(alpha, values))
            )
        for name, window, values in rolling_series(rng):
            out.writelines(
                f"rolling {name} {window} {x!r} {e}\n"
                for x, e in zip(values, rolling_reference(window, values))
            )
        for name, span, observations in time_window_series(rng):
            expected = time_window_reference(span, observations)
            out.writelines(
                f"time_window {name} {span} {t} {x!r} {e}\n"
                for (t, x), e in zip(observations, expected)
            )


if __name__ == "__main__":
    main()
