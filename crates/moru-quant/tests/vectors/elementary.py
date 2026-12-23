#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Generate the reference vectors of math::elementary in this directory.

Each reference is computed in decimal arithmetic (Python standard library
only), independently of the Rust implementation, from the exact value of a
binary64 input:

- exp(x) and ln(x): Decimal.exp and Decimal.ln, which the decimal module
  rounds correctly at the working precision (Python documentation,
  decimal.Decimal.exp and .ln).
- exp_m1(x) = exp(x) - 1 and ln_1p(x) = ln(1 + x), at a working precision
  large enough that the cancellation near x = 0 leaves OUTPUT_DIGITS
  significant digits; for |x| < SERIES_LIMIT they are summed from their
  Taylor series instead (exp: sum x^n/n!, ln(1+x): sum (-1)^(n+1) x^n/n).
- Cross-check: wherever both apply (SERIES_LIMIT / 10 <= |x| < SERIES_LIMIT)
  the series and the closed form must agree to OUTPUT_DIGITS digits, and
  ln(exp(x)) must recover x to OUTPUT_DIGITS digits where the working
  precision can hold exp(x) - 1 (|x| > ROUND_TRIP_MIN); the script aborts
  otherwise.

A reference value v is written as two binary64 numbers: hi, v rounded to
the nearest binary64, and lo, v - hi rounded, so a test can measure the
error of a result in units in the last place (ulp) of hi. Where |hi| is
below LO_SCALE_BELOW, lo is (v - hi) * LO_SCALE rounded instead: the
remainder of a tiny or subnormal hi would otherwise round to a multiple of
the smallest subnormal and lose the fraction of an ulp it measures. Inputs cover the
edges of each function's domain, the boundaries between its code paths,
and seeded random draws; the rows after the
CORRECTLY_ROUNDED_MARKER line are inputs where the result must be the
correctly rounded value itself. Run from the repository root
with `just vectors`, or directly:

    uv run crates/moru-quant/tests/vectors/elementary.py
"""

import decimal
import math
import os
import random
import struct
from decimal import Decimal as D

WORKING_DIGITS = 120
OUTPUT_DIGITS = 40
SERIES_LIMIT = D("1e-5")
ROUND_TRIP_MIN = D(10) ** -(WORKING_DIGITS - OUTPUT_DIGITS - 10)
SEED = 20261213
RANDOM_DRAWS = 300

decimal.getcontext().prec = WORKING_DIGITS


def from_bits(bits):
    return struct.unpack(">d", bits.to_bytes(8, "big"))[0]


def around(x):
    """x and its two binary64 neighbours: both sides of a code-path edge."""
    return [math.nextafter(x, -math.inf), x, math.nextafter(x, math.inf)]


# ln 2 rounded to binary64, written out so no platform libm is involved.
LN2 = 0.6931471805599453

# Below this |hi|, lo is written scaled by LO_SCALE (module docstring);
# tests/elementary.rs holds the same two values.
LO_SCALE_BELOW = 2.0**-900
LO_SCALE = D(2) ** 128

# A table step of exp's reduction: x = (32 m + j) STEP + r.
STEP = LN2 / 32

EXP_EDGES = [
    from_bits(0xC0874910D52D3051),  # underflow threshold
    -745.0,
    -744.44,
    -740.0,
    (-1022 * 32 - 0.5) * STEP,  # m = -1022: the lowest scale without the lift
    -708.0,
    -100.0,
    -20.0,
    -31.5 * STEP,  # m = -1, j = 0 from here up
    -0.5 * STEP,  # j = 31 to j = 0 with m = -1 to 0
    -(2.0**-28),
    -1e-300,
    1e-300,
    2.0**-28,
    0.5 * STEP,  # j = 0 to 1
    15.5 * STEP,
    31.5 * STEP,  # m = 0 to 1
    0.1,
    1.0,
    2.0,
    10.0,
    100.0,
    700.0,
    (1023 * 32 + 31.5) * STEP,  # m = 1024 from here up
    from_bits(0x40862E42FEFA39EF),  # overflow threshold
]

EXP_M1_EDGES = EXP_EDGES + [
    -40.0,  # from here down, -1
    -38.0,
    -1.0,
    -0.25,  # series below 1/4 in magnitude, table from it
    0.25,
    -0.125,
    0.125,
    6.5 * STEP,  # j = 6 to 7 near 1/8, inside the series path
    float.fromhex("0x1.20595d664c906p-3"),
    0.4,
    2.0**-54,  # below it, x
    -(2.0**-54),
    40.0,  # above it, exp(x)
    56.5 * LN2,
]

LN_EDGES = [
    5e-324,
    1e-310,
    from_bits(0x000FFFFFFFFFFFFF),  # largest subnormal: the lift
    2.2250738585072014e-308,
    1e-300,
    1e-10,
    0.5,
    0.9375,  # series near 1 within 1/16 of 1, table outside
    1.0 - 1e-10,
    1.0,
    1.0 + 1e-10,
    1.0625,
    1.0 + 8.5 / 128,  # j = 8 to 9
    1.0 + 127.5 / 128,  # j = 127 to 128 (F = 2)
    math.sqrt(2.0),
    2.0,
    math.e,
    10.0,
    1e10,
    1e300,
    1.7976931348623157e308,
]

LN_1P_EDGES = [
    -0.9999999999999999,
    -0.99,
    -0.5,
    -0.0625,  # series below 1/16 in magnitude, table from it
    -(2.0**-29),
    -(2.0**-54),  # below it, x
    -1e-300,
    1e-300,
    2.0**-54,
    2.0**-29,
    0.0625,
    1.0,
    2047.0 + 2.0**-42,  # 1 + x rounds: correction term not zero
    10.0,
    2.0**53,
    2.0**60 * (1.0 + 2.0**-40),
    1e300,
    1.7976931348623157e308,
]


# Inputs at which math::elementary must return the correctly rounded value:
# each floating-point branch edge and its two neighbours, where the result is
# correctly rounded (checked bit for bit by tests/elementary.rs, below
# CORRECTLY_ROUNDED_MARKER), so a change at an edge that keeps the result
# within 1 ulp but alters it shows there.
CORRECTLY_ROUNDED = {
    "exp_m1": [
        v
        for edge in (-40.0, -0.25, -(2.0**-54), 2.0**-54, 0.25, 40.0)
        for v in around(edge)
    ],
    "ln": [v for edge in (0.9375, 1.0625) for v in around(edge)],
    "ln_1p": [
        v for edge in (-0.0625, -(2.0**-54), 2.0**-54, 0.0625) for v in around(edge)
    ],
}

# The comment line that precedes the CORRECTLY_ROUNDED rows in the output.
CORRECTLY_ROUNDED_MARKER = "# correctly rounded:"


def finite_edges(edges):
    out = []
    for x in edges:
        out.extend(v for v in around(x) if math.isfinite(v))
    return out


def log_uniform(rng, low_exponent, high_exponent):
    """A binary64 in [2^low_exponent, 2^(high_exponent + 1)), built exactly
    (ldexp), so the draws do not depend on the platform's libm."""
    return math.ldexp(1.0 + rng.random(), rng.randint(low_exponent, high_exponent))


def inputs(rng):
    exp_inputs = finite_edges(EXP_EDGES)
    exp_inputs += [rng.uniform(-745.1, 709.78) for _ in range(RANDOM_DRAWS)]
    exp_inputs += [
        s * log_uniform(rng, -40, -1) for s in (-1, 1) for _ in range(RANDOM_DRAWS // 3)
    ]
    exp_m1_inputs = finite_edges(EXP_M1_EDGES)
    exp_m1_inputs += [rng.uniform(-40.0, 709.78) for _ in range(RANDOM_DRAWS)]
    exp_m1_inputs += [
        s * log_uniform(rng, -57, -1) for s in (-1, 1) for _ in range(RANDOM_DRAWS // 3)
    ]
    ln_inputs = finite_edges(LN_EDGES)
    ln_inputs += [
        x
        for x in (from_bits(rng.getrandbits(63)) for _ in range(RANDOM_DRAWS))
        if math.isfinite(x)
    ]
    ln_inputs += [rng.uniform(0.5, 2.0) for _ in range(RANDOM_DRAWS)]
    ln_1p_inputs = finite_edges(LN_1P_EDGES)
    ln_1p_inputs += [rng.uniform(-0.99, 1.0) for _ in range(RANDOM_DRAWS)]
    ln_1p_inputs += [log_uniform(rng, -50, 996) for _ in range(RANDOM_DRAWS)]
    ln_1p_inputs += [-log_uniform(rng, -50, -2) for _ in range(RANDOM_DRAWS // 3)]
    return {
        "exp": exp_inputs,
        "exp_m1": exp_m1_inputs,
        "ln": [x for x in ln_inputs if x > 0.0],
        "ln_1p": [x for x in ln_1p_inputs if x > -1.0],
    }


def exp_series(x):
    total, term, n = D(0), x, 1
    while term != 0 and abs(term) > abs(total) * D(10) ** -WORKING_DIGITS:
        total += term
        n += 1
        term = term * x / n
    return total


def ln_1p_series(x):
    total, power, n = D(0), x, 1
    while abs(power) > abs(x) * D(10) ** -WORKING_DIGITS:
        total += power / n if n % 2 == 1 else -power / n
        n += 1
        power *= x
    return total


def agree(a, b):
    return a == b or abs(a - b) <= D(10) ** -OUTPUT_DIGITS * max(abs(a), abs(b))


def reference(name, x):
    v = D(x)
    if name == "exp":
        out = v.exp()
        # Only where the working precision holds exp(x) - 1 to OUTPUT_DIGITS.
        if abs(v) > ROUND_TRIP_MIN and not agree(out.ln(), v):
            raise SystemExit(f"ln(exp(x)) != x at x={x!r}")
        return out
    if name == "ln":
        return v.ln()
    if name == "exp_m1":
        if abs(v) < SERIES_LIMIT:
            series = exp_series(v)
            if abs(v) >= SERIES_LIMIT / 10 and not agree(series, v.exp() - 1):
                raise SystemExit(f"exp_m1 methods disagree at x={x!r}")
            return series
        return v.exp() - 1
    if name == "ln_1p":
        if abs(v) < SERIES_LIMIT:
            series = ln_1p_series(v)
            if abs(v) >= SERIES_LIMIT / 10 and not agree(series, (1 + v).ln()):
                raise SystemExit(f"ln_1p methods disagree at x={x!r}")
            return series
        return (1 + v).ln()
    raise ValueError(name)


def split(value):
    hi = float(value)
    rest = value - D(hi)
    if abs(hi) < LO_SCALE_BELOW:
        rest *= LO_SCALE
    return hi, float(rest)


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    rng = random.Random(SEED)
    with open(os.path.join(here, "elementary.txt"), "w") as out:
        out.write(
            "# math::elementary references at exact binary64 inputs: the\n"
            "# correctly rounded value as hi + lo (hi the nearest binary64,\n"
            "# lo the rounded remainder, times 2^128 where |hi| < 2^-900);\n"
            "# generated by elementary.py in this\n"
            "# directory (decimal arithmetic, cross-checked by Taylor series).\n"
            "# function x hi lo\n"
        )
        for name, xs in inputs(rng).items():
            for x in xs:
                hi, lo = split(reference(name, x))
                if math.isinf(hi):
                    # Overflow: no finite reference; tests check it apart.
                    continue
                out.write(f"{name} {x!r} {hi!r} {lo!r}\n")
        out.write(f"{CORRECTLY_ROUNDED_MARKER} rows a test checks bit for bit\n")
        for name, xs in CORRECTLY_ROUNDED.items():
            for x in xs:
                hi, lo = split(reference(name, x))
                out.write(f"{name} {x!r} {hi!r} {lo!r}\n")


if __name__ == "__main__":
    main()
