#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Generate the implied-volatility reference vectors in this directory.

For each case, in arbitrary-precision decimal arithmetic (Python standard
library only), independently of the Rust implementation:

- the generalized Black-Scholes-Merton price at a chosen volatility,
  call = S e^((b-r)T) N(d1) - K e^(-rT) N(d2), put = K e^(-rT) N(-d2) -
  S e^((b-r)T) N(-d1), d1 = (ln(S/K) + (b + s^2/2) T) / (s sqrt(T)),
  d2 = d1 - s sqrt(T) (E. G. Haug, The Complete Guide to Option Pricing
  Formulas, 2nd ed., 2007, section 1.1.6), with N the series of normal.py
  in this directory;
- that price rounded to the nearest binary64, the price the test passes;
- the volatility whose decimal price equals exactly that binary64 price,
  by bisection on [LOW, HIGH] to BISECTION_STEPS halvings;
- a second method: Newton's iteration on the same decimal price from the
  chosen volatility, which must agree with the bisection to
  10^-AGREEMENT_DIGITS, or the script aborts.

Every case keeps vega, S e^((b-r)T) phi(d1) sqrt(T), at least
MIN_VEGA_SHARE of max(S e^((b-r)T), K e^(-rT)) (the script aborts
otherwise), where a binary64 price still determines the volatility to
the tolerance the file states. Market data are generic made-up values.

Output format (docs/design/architecture.md#verification): `#` header lines
naming the source, the tolerance and the columns, then one case per line,
inputs as exact binary64 values and outputs to OUTPUT_DIGITS digits. Run
from the repository root with `just vectors`, or directly:

    uv run crates/moru-quant/tests/vectors/implied_volatility.py
"""

import decimal
import os
from decimal import Decimal as D

import normal

# The series of normal.py cancels about e^(x^2/2) for x < 0. |d| reaches
# 27.4 at the first bisection midpoints of the long-dated cases, a loss of
# about 10^163, so 400 digits leave over 200.
WORKING_DIGITS = 400
OUTPUT_DIGITS = 25
AGREEMENT_DIGITS = 40
BISECTION_STEPS = 200
LOW, HIGH = D("1e-9"), D(20)
MIN_VEGA_SHARE = D("1e-3")

normal.WORKING_DIGITS = WORKING_DIGITS
decimal.getcontext().prec = WORKING_DIGITS

# (option type, spot, strike, rate, cost of carry, time, volatility)
CASES = [
    ("call", 100.0, 100.0, 0.05, 0.05, 1.0, 0.2),
    ("put", 100.0, 100.0, 0.05, 0.05, 1.0, 0.2),
    ("call", 100.0, 120.0, 0.03, 0.01, 0.75, 0.25),
    ("put", 100.0, 80.0, 0.03, 0.01, 0.75, 0.25),
    ("call", 100.0, 80.0, 0.02, 0.0, 2.0, 0.35),
    ("put", 100.0, 125.0, 0.02, 0.0, 2.0, 0.35),
    ("call", 50.0, 52.5, -0.01, -0.02, 0.1, 0.15),
    ("put", 50.0, 47.5, -0.01, -0.02, 0.1, 0.15),
    ("call", 1.25, 1.3, 0.04, 0.015, 0.5, 0.08),
    ("put", 1.25, 1.2, 0.04, 0.015, 0.5, 0.08),
    ("call", 2500.0, 2600.0, 0.01, -0.02, 0.02, 0.6),
    ("put", 2500.0, 2400.0, 0.01, -0.02, 0.02, 0.6),
    ("call", 100.0, 150.0, 0.05, 0.05, 30.0, 0.3),
    ("put", 100.0, 60.0, 0.05, 0.05, 30.0, 0.3),
    ("call", 100.0, 100.0, 0.0, 0.0, 1.0, 0.02),
    ("put", 100.0, 101.0, 0.0, 0.0, 1.0, 0.02),
    ("call", 100.0, 200.0, 0.05, 0.03, 1.0, 1.5),
    ("put", 100.0, 300.0, 0.05, 0.03, 1.0, 1.5),
    ("call", 100.0, 100.0, 0.05, 0.0, 0.5, 5.0),
    ("put", 100.0, 100.0, 0.05, 0.0, 0.5, 5.0),
]


# Long-dated at extreme rates: |r T| and |(b - r) T| of 18 and more, where the
# error of a binary64 price moves the root beyond 1e-12.
LONG_CASES = [
    ("call", 100.0, 8e-17, 0.9, -0.9, 40.0, 0.3),
    ("put", 100.0, 8e-15, 0.6, -0.8, 40.0, 0.3),
    ("call", 100.0, 5e-15, 0.5, -0.9, 40.0, 0.4),
    ("call", 100.0, 6e8, 0.9, 0.4, 45.0, 0.35),
    ("put", 100.0, 100.0, 0.9, 0.0, 20.0, 0.5),
]

# At the edge of the documented contract: vega just above MIN_VEGA_SHARE of
# the scale and |r T|, |(b - r) T| up to MAX_EDGE_PRODUCT, where the error of a
# binary64 price moves the root beyond 1e-12 (both are quotes an
# audit found at 1.77e-12 and 1.70e-12, 2026-12-23).
EDGE_CASES = [
    (
        "call",
        0.004426297803682811,
        0.0013411728917031998,
        0.12977493432566212,
        -0.006385942257538205,
        68.14803066490461,
        0.023402026544775897,
    ),
    (
        "put",
        44679.61081811266,
        55813.070188388214,
        0.5359996148731868,
        -0.014694621993912214,
        16.401813760893447,
        0.030302506888852252,
    ),
]
MAX_EDGE_PRODUCT = D(10)


def price(kind, spot, strike, rate, carry, time, vol):
    s = vol * time.sqrt()
    d1 = ((spot / strike).ln() + carry * time) / s + s / 2
    d2 = d1 - s
    discounted_spot = spot * ((carry - rate) * time).exp()
    discounted_strike = strike * (-rate * time).exp()
    if kind == "call":
        return discounted_spot * normal.cdf_series(
            d1
        ) - discounted_strike * normal.cdf_series(d2)
    return discounted_strike * normal.cdf_series(
        -d2
    ) - discounted_spot * normal.cdf_series(-d1)


def vega(spot, strike, rate, carry, time, vol):
    s = vol * time.sqrt()
    d1 = ((spot / strike).ln() + carry * time) / s + s / 2
    return spot * ((carry - rate) * time).exp() * normal.pdf(d1) * time.sqrt()


def bisect(kind, inputs, target):
    low, high = LOW, HIGH
    for _ in range(BISECTION_STEPS):
        mid = (low + high) / 2
        if price(kind, *inputs, mid) < target:
            low = mid
        else:
            high = mid
    return (low + high) / 2


def newton(kind, inputs, target, start):
    vol = start
    for _ in range(100):
        step = (price(kind, *inputs, vol) - target) / vega(*inputs, vol)
        vol -= step
        if abs(step) < D(10) ** -(WORKING_DIGITS - 10):
            return vol
    raise SystemExit(f"Newton did not converge for {kind} {inputs}")


def check_edge(cases):
    for kind, *values, _vol in cases:
        _spot, _strike, rate, carry, time = (D(v) for v in values)
        if max(abs(rate * time), abs((carry - rate) * time)) > MAX_EDGE_PRODUCT:
            raise SystemExit(f"rate products above {MAX_EDGE_PRODUCT}: {kind} {values}")


def write(name, cases, tolerance):
    here = os.path.dirname(os.path.abspath(__file__))
    rows = []
    for kind, *values, vol in cases:
        inputs = [D(v) for v in values]
        spot, strike, rate, carry, time = inputs
        scale = max(spot * ((carry - rate) * time).exp(), strike * (-rate * time).exp())
        if vega(*inputs, D(vol)) < MIN_VEGA_SHARE * scale:
            raise SystemExit(
                f"vega below {MIN_VEGA_SHARE} of the scale: {kind} {values} {vol}"
            )
        quoted = float(price(kind, *inputs, D(vol)))
        implied = bisect(kind, inputs, D(quoted))
        second = newton(kind, inputs, D(quoted), D(vol))
        if abs(implied - second) > D(10) ** -AGREEMENT_DIGITS:
            raise SystemExit(f"bisection and Newton differ: {kind} {values} {vol}")
        fields = [kind, *(repr(v) for v in values), repr(quoted)]
        rows.append(" ".join(fields) + " " + format(implied, f".{OUTPUT_DIGITS - 1}e"))
    with open(os.path.join(here, name), "w") as out:
        out.write(
            "# Implied volatility references; generated by implied_volatility.py in this\n"
            "# directory (decimal BSM price rounded to binary64, inverted by bisection and\n"
            "# checked by Newton's method; Haug, The Complete Guide to Option Pricing\n"
            "# Formulas, 2nd ed., 1.1.6).\n"
            f"# tolerance: absolute {tolerance} on volatility\n"
            "# columns: option_type spot strike rate cost_of_carry time price | volatility\n"
        )
        out.writelines(row + "\n" for row in rows)


def main():
    write("implied_volatility.txt", CASES, "1e-12")
    write("implied_volatility_long.txt", LONG_CASES, "2e-11")
    check_edge(EDGE_CASES)
    write("implied_volatility_edge.txt", EDGE_CASES, "2e-11")


if __name__ == "__main__":
    main()
