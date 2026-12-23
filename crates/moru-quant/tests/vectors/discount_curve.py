#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Generate the discount-curve reference vectors here.

For each made-up curve (binary64 node times and discount factors), each
interpolation and each query, in arbitrary-precision decimal arithmetic
(Python standard library only), independently of the Rust implementation,
from the closed-form definitions in docs/design/architecture.md
(#discount-curves):

- node zero rates r_i = -ln(P_i) / t_i;
- before the first node the zero rate is flat at r_0, and P(0) = 1;
- linear_zero_rate: r(t) = r_i + w (r_{i+1} - r_i), P(t) = e^(-r(t) t);
- log_linear_discount: ln P(t) = ln P_i + w (ln P_{i+1} - ln P_i),
  r(t) = -ln P(t) / t;
  with w = (t - t_i) / (t_{i+1} - t_i);
- forward rates (ln P(s) - ln P(e)) / (e - s).

An arithmetic cross-check, not an independent reference: ln P(t) of the
log-linear interpolation is also formed as the weighted mean
((t_{i+1} - t) ln P_i + (t - t_i) ln P_{i+1}) / (t_{i+1} - t_i), which must
agree to 10^-AGREEMENT_DIGITS, or the script aborts.

The tolerances are the largest of each query's documented bound over the
cases. Market data are generic made-up values.

Output format (docs/design/architecture.md#verification): `#` header lines
naming the source, the tolerance and the columns, then one case per line,
inputs as exact binary64 values and outputs to OUTPUT_DIGITS digits. Run
from the repository root with `just vectors`, or directly:

    uv run crates/moru-quant/tests/vectors/discount_curve.py
"""

import decimal
import itertools
import os
import random
from decimal import Decimal as D

WORKING_DIGITS = 60
OUTPUT_DIGITS = 25
AGREEMENT_DIGITS = 50
EPSILON = D(2) ** -52
# The documented error bound of DiscountCurve: (FACTOR_BASE + FACTOR_SCALE M) eps.
FACTOR_BASE = 4
FACTOR_SCALE = 4

decimal.getcontext().prec = WORKING_DIGITS

INTERPOLATIONS = ["linear_zero_rate", "log_linear_discount"]

# (node times, discount factors), made up.
CURVES = [
    (
        [0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0],
        [0.99251, 0.98502, 0.97045, 0.94176, 0.86071, 0.74082, 0.40657],
    ),
    # Negative rates.
    ([0.5, 1.0, 3.0], [1.0012, 1.0021, 1.0045]),
    # One node: flat up to it.
    ([2.0], [0.95]),
    # Short and long ends near the rate bound, a steep middle.
    ([0.01, 0.02, 7.5, 100.0], [0.9905, 0.9995, 0.61, 1e-40]),
    # A short first node at the smallest factor accepted, its rate past
    # MAX_RATE by rounding, before a long interval: the interpolation must
    # use the node's exact rate, not the rate clamped to MAX_RATE.
    ([0.001, 100.0], [0.9990004998333746, 1.9287498479639178e-22]),
]

# Random curves with steep rates of either sign, which stress the error
# bounds (DiscountCurve's docs bound the error by the bracketing nodes'
# |r t| and |ln P|, which can be large where the interpolated r(t) t is not).
RANDOM_SEED = 20261214
RANDOM_CURVES = 24
MAX_RANDOM_NODES = 6
MAX_RANDOM_RATE = 0.99


def random_curves():
    rng = random.Random(RANDOM_SEED)
    curves = []
    for _ in range(RANDOM_CURVES):
        nodes = rng.randint(2, MAX_RANDOM_NODES)
        times = sorted({float(D(10) ** D(rng.uniform(-2, 2))) for _ in range(nodes)})
        factors = [
            float((-D(rng.uniform(-MAX_RANDOM_RATE, MAX_RANDOM_RATE)) * D(t)).exp())
            for t in times
        ]
        curves.append((times, factors))
    return curves


# Query times inside each first interval and between nodes, as fractions of
# the interval; plus 0, every node and the curve's last time.
FRACTIONS = ["0.5", "0.125", "0.9375"]


def queries(times):
    out = [0.0]
    previous = 0.0
    for t in times:
        for f in FRACTIONS:
            out.append(float(D(previous) + D(f) * (D(t) - D(previous))))
        out.append(t)
        previous = t
    return sorted(set(out))


def scale(times, logs, rates, t):
    """M of the docs: the largest |r_i t| and |ln P_i| of the nodes
    bracketing t (the first node alone before it, the node itself at one)."""
    t = D(t)
    nodes = [D(x) for x in times]
    if t <= nodes[0]:
        near = [0]
    elif t in nodes:
        near = [nodes.index(t)]
    else:
        i = max(k for k, x in enumerate(nodes) if x < t)
        near = [i, i + 1]
    return max(max(abs(rates[k] * t), abs(logs[k])) for k in near)


def log_discount(times, logs, rates, kind, t):
    t = D(t)
    nodes = [D(x) for x in times]
    if t == 0:
        return D(0)
    if t <= nodes[0]:
        return logs[0] if t == nodes[0] else -rates[0] * t
    for i in range(len(nodes) - 1):
        low, high = nodes[i], nodes[i + 1]
        if t == high:
            return logs[i + 1]
        if low < t < high:
            w = (t - low) / (high - low)
            if kind == "linear_zero_rate":
                return -(rates[i] + w * (rates[i + 1] - rates[i])) * t
            value = logs[i] + w * (logs[i + 1] - logs[i])
            check = ((high - t) * logs[i] + (t - low) * logs[i + 1]) / (high - low)
            if abs(value - check) > D(10) ** -AGREEMENT_DIGITS:
                raise SystemExit(f"log-linear forms disagree at {t}")
            return value
    raise SystemExit(f"query {t} past the curve")


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    points, forwards = [], []
    factor_bound, rate_bound, forward_bound = D(0), D(0), D(0)
    for times, factors in CURVES + random_curves():
        logs = [D(p).ln() for p in factors]
        rates = [-lg / D(t) for lg, t in zip(logs, times)]
        nodes = (
            ",".join(repr(t) for t in times) + " " + ",".join(repr(p) for p in factors)
        )
        for kind in INTERPOLATIONS:
            qs = queries(times)
            for t in qs:
                lg = log_discount(times, logs, rates, kind, t)
                rate = rates[0] if t == 0 else -lg / D(t)
                m = scale(times, logs, rates, t)
                # DiscountCurve::discount_factor: relative error below
                # (FACTOR_BASE + FACTOR_SCALE M) eps; zero_rate: absolute
                # below that over t, off t = 0 (docs of each).
                factor_bound = max(
                    factor_bound, (FACTOR_BASE + FACTOR_SCALE * m) * EPSILON
                )
                if t != 0:
                    rate_bound = max(
                        rate_bound, (FACTOR_BASE + FACTOR_SCALE * m) * EPSILON / D(t)
                    )
                points.append(
                    f"{kind} {nodes} {t!r} "
                    + format(lg.exp(), f".{OUTPUT_DIGITS - 1}e")
                    + " "
                    + format(rate, f".{OUTPUT_DIGITS - 1}e")
                )
            for start, end in itertools.pairwise(qs):
                a = log_discount(times, logs, rates, kind, start)
                b = log_discount(times, logs, rates, kind, end)
                value = (a - b) / (D(end) - D(start))
                # DiscountCurve::forward_rate: absolute error below
                # 2 (FACTOR_BASE + FACTOR_SCALE max M) eps / (end - start).
                m = max(
                    scale(times, logs, rates, start), scale(times, logs, rates, end)
                )
                forward_bound = max(
                    forward_bound,
                    2
                    * (FACTOR_BASE + FACTOR_SCALE * m)
                    * EPSILON
                    / (D(end) - D(start)),
                )
                forwards.append(
                    f"{kind} {nodes} {start!r} {end!r} "
                    + format(value, f".{OUTPUT_DIGITS - 1}e")
                )
    source = (
        "# closed-form interpolation of docs/design/architecture.md#discount-curves\n"
    )
    write(
        os.path.join(here, "discount_curve.txt"),
        "# Discount-curve references; generated by discount_curve.py in this\n"
        "# directory (decimal arithmetic on the binary64 nodes), from the\n"
        + source
        + f"# tolerance: relative {up(factor_bound)} on discount_factor\n"
        f"# tolerance: absolute {up(rate_bound)} on zero_rate\n"
        "# columns: interpolation times factors time | discount_factor zero_rate\n",
        points,
    )
    write(
        os.path.join(here, "forward_rate.txt"),
        "# Forward-rate references; generated by discount_curve.py in this\n"
        "# directory (decimal arithmetic on the binary64 nodes), from the\n"
        + source
        + f"# tolerance: absolute {up(forward_bound)} on forward_rate\n"
        "# columns: interpolation times factors start end | forward_rate\n",
        forwards,
    )


def up(bound):
    """`bound` to three significant digits, rounded up."""
    with decimal.localcontext() as context:
        context.prec = 3
        context.rounding = decimal.ROUND_CEILING
        return format(+bound, ".2e")


def write(path, header, rows):
    with open(path, "w") as out:
        out.write(header)
        out.writelines(row + "\n" for row in rows)


if __name__ == "__main__":
    main()
