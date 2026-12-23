#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Generate the covariance and correlation reference vectors in this directory.

Every matrix is computed from its source's formula in arbitrary-precision
decimal arithmetic (Python standard library only), independently of the
Rust implementation:

- sample covariance, in exact rationals, sum_t (x_t - mean x)(y_t - mean y) / (n - 1) and
  sample correlation cov(x, y) / sqrt(var x var y);
- the exponentially weighted covariance of RiskMetrics (J.P. Morgan/Reuters,
  RiskMetrics - Technical Document, 4th ed., 1996, section 5.2.1, eq. [5.3]
  and Table 5.3; section 5.2.1.1 for covariances), written as the explicit
  weighted sum rather than the recursion:
  lambda^(n-1) x_1 y_1 + sum_{t=2..n} (1 - lambda) lambda^(n-t) x_t y_t,
  the mean taken as zero and the first product as the seed; its correlation
  divides by the two weighted volatilities;
- Ledoit-Wolf shrinkage toward a scaled identity (O. Ledoit, M. Wolf, J. of
  Multivariate Analysis 88(2), 2004, section 3.2, Lemmas 3.2-3.5 and eq.
  (14)), in exact rationals: with y the demeaned returns, S = sum y y' / n,
  ||A||^2 = tr(A A') / k, m = tr(S) / k, d^2 = ||S - m I||^2,
  b^2 = min(sum_t ||y_t y_t' - S||^2 / n^2, d^2), intensity b^2 / d^2
  (0 when d^2 = 0) and the estimate intensity m I + (1 - intensity) S.

A matrix the panel does not define (a correlation with a zero variance) is
written as `undefined`. Panels are made-up: a common factor plus noise,
drawn with Python's `random` and basic arithmetic only, so the inputs do
not depend on the platform's libm; each value is written exactly (repr
round-trips binary64). Run from the repository root with `just vectors`,
or directly:

    uv run crates/moru-quant/tests/vectors/covariance.py
"""

import os
import random
from decimal import Decimal as D
from decimal import getcontext
from fractions import Fraction

OUTPUT_DIGITS = 25
SEED = 20261214
DECAYS = ["0.94", "0.97", "0", "1"]
getcontext().prec = 50


def factor_panel(rng, k, n, scale, loadings):
    """k series sharing one factor: loading * f + noise, per period."""
    columns = [[] for _ in range(k)]
    for _ in range(n):
        f = scale * (rng.random() + rng.random() - 1.0)
        for i in range(k):
            noise = scale * (rng.random() - 0.5)
            columns[i].append(loadings[i] * f + noise)
    return columns


def panels(rng):
    return [
        ("one", [[0.01, 0.03, -0.01]]),
        ("pair", [[0.01, 0.03, -0.01], [0.02, 0.0, 0.01]]),
        ("opposite", [[0.01, 0.03, -0.01], [-0.01, -0.05, 0.03]]),
        ("factor3", factor_panel(rng, 3, 60, 0.02, [1.0, 0.6, -0.4])),
        ("factor5", factor_panel(rng, 5, 1000, 0.01, [1.2, 1.0, 0.5, 0.0, -0.8])),
        ("constant", [[0.002] * 6, [0.01, -0.02, 0.005, 0.0, 0.03, -0.01]]),
        ("zeros", [[0.0] * 5, [0.01, -0.02, 0.005, 0.0, 0.03]]),
        (
            "wide",
            factor_panel(rng, 8, 4, 0.02, [1.0, 0.8, 0.6, 0.4, 0.2, 0.0, -0.2, -0.4]),
        ),
        # b^2 above d^2 > 0: the Ledoit-Wolf bound binds, intensity 1.
        ("clipped", [[0.01, -0.01, 0.0], [0.0, 0.01, -0.01]]),
    ]


def sample_covariance(columns):
    # Exact rationals: a decimal mean of equal values can round, which would
    # give a constant series a tiny non-zero variance.
    exact = [[Fraction(v) for v in c] for c in columns]
    n = len(exact[0])
    means = [sum(c) / n for c in exact]
    return [
        [
            to_decimal(sum((a - mi) * (b - mj) for a, b in zip(ci, cj)) / (n - 1))
            for cj, mj in zip(exact, means)
        ]
        for ci, mi in zip(exact, means)
    ]


def ledoit_wolf(columns):
    exact = [[Fraction(v) for v in c] for c in columns]
    k, n = len(exact), len(exact[0])
    ys = [[v - sum(c) / n for v in c] for c in exact]
    s = [[sum(a * b for a, b in zip(yi, yj)) / n for yj in ys] for yi in ys]
    m = sum(s[i][i] for i in range(k)) / k
    d2 = (
        sum((s[i][j] - (m if i == j else 0)) ** 2 for i in range(k) for j in range(k))
        / k
    )
    b2_bar = (
        sum(
            (ys[i][t] * ys[j][t] - s[i][j]) ** 2
            for t in range(n)
            for i in range(k)
            for j in range(k)
        )
        / k
        / n**2
    )
    b2 = min(b2_bar, d2)
    intensity = Fraction(0) if d2 == 0 else b2 / d2
    estimate = [
        [
            intensity * m * (1 if i == j else 0) + (1 - intensity) * s[i][j]
            for j in range(k)
        ]
        for i in range(k)
    ]
    return to_decimal(intensity), [[to_decimal(v) for v in row] for row in estimate]


def to_decimal(q):
    return D(q.numerator) / D(q.denominator)


def power(base, exponent):
    """base^exponent with 0^0 = 1 (Decimal raises on 0 ** 0)."""
    return D(1) if exponent == 0 else base**exponent


def ewma_covariance(columns, decay):
    n = len(columns[0])
    weights = [power(decay, n - 1)] + [
        (1 - decay) * power(decay, n - t) for t in range(2, n + 1)
    ]
    return [
        [sum(w * a * b for w, a, b in zip(weights, ci, cj)) for cj in columns]
        for ci in columns
    ]


def correlation(matrix):
    k = len(matrix)
    if any(matrix[i][i] == 0 for i in range(k)):
        return None
    return [
        [
            D(1) if i == j else matrix[i][j] / (matrix[i][i] * matrix[j][j]).sqrt()
            for j in range(k)
        ]
        for i in range(k)
    ]


def fmt(v):
    if v == 0:
        return "0"
    return format(+v, f".{OUTPUT_DIGITS - 1}e")


def flat(matrix):
    if matrix is None:
        return "undefined"
    return " ".join(fmt(v) for row in matrix for v in row)


def main():
    rng = random.Random(SEED)
    lines = [
        "# covariance references; generated by covariance.py in this directory",
        "# (decimal arithmetic from each source's formula).",
        "# asset <panel> <returns...>, one line per asset, in order",
        "# <panel> covariance|correlation <k*k values, row-major|undefined>",
        "# <panel> ewma_covariance|ewma_correlation <decay> <k*k values|undefined>",
        "# <panel> ledoit_wolf <intensity> <k*k values>",
        "# tolerance: relative 1e-12 on covariance",
        "# tolerance: absolute 1e-12 on correlation",
        "# tolerance: absolute 1e-12 on intensity",
    ]
    for name, columns in panels(rng):
        for column in columns:
            lines.append(f"asset {name} " + " ".join(repr(v) for v in column))
        exact = [[D(v) for v in c] for c in columns]
        sample = sample_covariance(exact)
        lines.append(f"{name} covariance {flat(sample)}")
        lines.append(f"{name} correlation {flat(correlation(sample))}")
        intensity, shrunk = ledoit_wolf(columns)
        lines.append(f"{name} ledoit_wolf {fmt(intensity)} {flat(shrunk)}")
        for decay in DECAYS:
            weighted = ewma_covariance(exact, D(decay))
            lines.append(f"{name} ewma_covariance {decay} {flat(weighted)}")
            lines.append(
                f"{name} ewma_correlation {decay} {flat(correlation(weighted))}"
            )
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "covariance.txt")
    with open(path, "w", encoding="utf-8") as out:
        out.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
