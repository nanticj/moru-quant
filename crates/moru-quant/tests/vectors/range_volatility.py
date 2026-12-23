#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Generate the range-based volatility reference vectors in this directory.

For each made-up series of open / high / low / close bars, in
arbitrary-precision decimal arithmetic (Python standard library only),
independently of the Rust implementation, the four estimators as printed
in P. J. Kempthorne, Case Study: Estimating Historical Volatility of the
S&P 500, MIT OpenCourseWare 18.642, Fall 2024, sections 1.2-1.4 and 1.6
(a secondary source; the original papers were not read):

- Parkinson: sqrt(sum ln(H/L)^2 / (4 ln 2 n));
- Garman-Klass: sqrt(sum [ln(H/L)^2 / 2 - (2 ln 2 - 1) ln(C/O)^2] / n);
- Rogers-Satchell: sqrt(sum [ln(H/C) ln(H/O) + ln(L/C) ln(L/O)] / n);
- Yang-Zhang over bars 1..n with bar 0 supplying the previous close:
  sqrt(V(o) + k V(c) + (1 - k) mean(rs)), o = ln(O_i / C_(i-1)),
  c = ln(C_i / O_i), V the sample variance (n - 1), k = (alpha - 1) /
  (alpha + (n + 1) / (n - 1)), alpha = 1.34.

An arithmetic cross-check, not an independent reference: the Yang-Zhang
sample variances are summed twice, by a two-pass mean-then-deviations form
and directly, which must agree to 10^-AGREEMENT_DIGITS, or the script
aborts. The independent check is tests/estimate_range.rs, on bars
simulated with a known volatility.

The tolerance: each log return of a bar carries an absolute error of a few
binary64 epsilon, about 1e-15 relative to returns of 1e-2 to 5e-2 here,
and the averages add a few n epsilon; 1e-12 relative leaves a wide margin.

Output format (docs/design/architecture.md#verification): `#` header lines
naming the source, the tolerance and the columns, then one case per line,
inputs as exact binary64 values (bars as `open,high,low,close` joined by
`;`) and outputs to OUTPUT_DIGITS digits. Run from the repository root
with `just vectors`, or directly:

    uv run crates/moru-quant/tests/vectors/range_volatility.py
"""

import decimal
import os
from decimal import Decimal as D

WORKING_DIGITS = 60
OUTPUT_DIGITS = 25
AGREEMENT_DIGITS = 50
ALPHA = D("1.34")

decimal.getcontext().prec = WORKING_DIGITS

# Made-up bar series: (open, high, low, close) per bar.
SERIES = [
    [
        (100.0, 101.5, 99.0, 100.8),
        (100.6, 101.0, 99.6, 99.9),
        (100.2, 102.3, 100.1, 102.0),
        (101.7, 101.9, 100.4, 100.5),
    ],
    [
        (25.0, 25.75, 24.5, 25.5),
        (25.25, 25.6, 24.9, 25.0),
        (25.1, 25.1, 24.2, 24.3),
        (24.6, 25.4, 24.6, 25.4),
        (25.5, 26.0, 25.3, 25.9),
        (25.8, 25.95, 25.05, 25.2),
    ],
    [
        (1.2500, 1.2575, 1.2480, 1.2550),
        (1.2540, 1.2560, 1.2410, 1.2430),
        (1.2445, 1.2500, 1.2400, 1.2495),
    ],
    [
        (3150.0, 3210.0, 3105.0, 3190.0),
        (3205.0, 3260.0, 3180.0, 3250.0),
        (3240.0, 3245.0, 3120.0, 3130.0),
        (3100.0, 3140.0, 3050.0, 3075.0),
        (3080.0, 3180.0, 3070.0, 3170.0),
        (3175.0, 3200.0, 3160.0, 3165.0),
        (3150.0, 3190.0, 3140.0, 3185.0),
    ],
]


def ln(x):
    return x.ln()


def parkinson(bars):
    total = sum(ln(h / l) ** 2 for _, h, l, _ in bars)
    return (total / (4 * ln(D(2)) * len(bars))).sqrt()


def garman_klass(bars):
    total = sum(
        ln(h / l) ** 2 / 2 - (2 * ln(D(2)) - 1) * ln(c / o) ** 2 for o, h, l, c in bars
    )
    return (total / len(bars)).sqrt()


def rs_term(bar):
    o, h, l, c = bar
    return ln(h / c) * ln(h / o) + ln(l / c) * ln(l / o)


def rogers_satchell(bars):
    return (sum(rs_term(b) for b in bars) / len(bars)).sqrt()


def sample_variance(xs):
    n = len(xs)
    mean = sum(xs) / n
    return sum((x - mean) ** 2 for x in xs) / (n - 1)


def sample_variance_direct(xs):
    n = len(xs)
    return (sum(x * x for x in xs) - sum(xs) ** 2 / n) / (n - 1)


def yang_zhang(bars, variance):
    periods = bars[1:]
    n = len(periods)
    overnight = [ln(b[0] / a[3]) for a, b in zip(bars, periods)]
    open_to_close = [ln(c / o) for o, _, _, c in periods]
    rs = sum(rs_term(b) for b in periods) / n
    k = (ALPHA - 1) / (ALPHA + D(n + 1) / D(n - 1))
    return (variance(overnight) + k * variance(open_to_close) + (1 - k) * rs).sqrt()


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    rows = []
    for series in SERIES:
        bars = [tuple(D(p) for p in bar) for bar in series]
        text = ";".join(",".join(repr(p) for p in bar) for bar in series)
        first = yang_zhang(bars, sample_variance)
        second = yang_zhang(bars, sample_variance_direct)
        if abs(first - second) > D(10) ** -AGREEMENT_DIGITS:
            raise SystemExit(f"Yang-Zhang variance forms differ: {series}")
        for name, value in [
            ("parkinson", parkinson(bars)),
            ("garman_klass", garman_klass(bars)),
            ("rogers_satchell", rogers_satchell(bars)),
            ("yang_zhang", first),
        ]:
            rows.append(f"{name} {text} " + format(value, f".{OUTPUT_DIGITS - 1}e"))
    with open(os.path.join(here, "range_volatility.txt"), "w") as out:
        out.write(
            "# Range-based volatility references; generated by range_volatility.py\n"
            "# in this directory (decimal Parkinson, Garman-Klass, Rogers-Satchell and\n"
            "# Yang-Zhang as printed in Kempthorne, MIT OCW 18.642, Fall 2024, "
            "1.2-1.4, 1.6).\n"
            "# tolerance: relative 1e-12 on volatility\n"
            "# columns: estimator bars | volatility\n"
        )
        out.writelines(row + "\n" for row in rows)


if __name__ == "__main__":
    main()
