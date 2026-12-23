#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Generate the return-statistics reference vectors in this directory.

Every statistic is computed from its source's formula in arbitrary-precision
decimal arithmetic (Python standard library only), independently of the
Rust implementation, which takes other routes (scaled deviations, log
equity, excess kurtosis):

- mean, sample standard deviation (n - 1), the moment estimators
  g1 = m3 / m2^(3/2) and g2 = m4 / m2^2 - 3 with mk = sum (r - mean)^k / n
  (Joanes & Gill, The Statistician 47(1), 1998);
- Sharpe ratio mean / sd; probabilistic Sharpe ratio
  Phi((SR - SR*) sqrt(n - 1) / sqrt(1 - g1 SR + (g4 - 1)/4 SR^2)) with the
  raw kurtosis g4 = m4 / m2^2, as Bailey and Lopez de Prado write it
  (J. of Risk 15(2), 2012); Phi from normal.py in this directory;
- the expected maximum Sharpe ratio of N trials,
  SR0 = sqrt(V) ((1 - gamma) Phi^-1(1 - 1/N) + gamma Phi^-1(1 - 1/(N e))),
  0 for N = 1, with the upper quantiles solved by Newton's method on
  normal.py's Phi, and the deflated Sharpe ratio, the probabilistic Sharpe
  ratio against SR0 (Bailey and Lopez de Prado, J. of Portfolio Management
  40(5), 2014);
- the minimum backtest length in years, (SR0 / target)^2 with V = 1
  (Bailey, Borwein, Lopez de Prado and Zhu, Notices of the AMS 61(5), 2014,
  Theorem 3.1);
- Sortino ratio mean / sqrt(sum min(r, 0)^2 / n);
- the equity curve E0 = 1, Ei = Ei-1 (1 + ri) (simple) or Ei-1 exp(ri)
  (log), its maximum drawdown max(1 - Ei / peak) and the longest run of
  periods with Ei below the running peak;
- Calmar ratio (En^(P/n) - 1) / maximum drawdown for P periods a year;
- hit rate: the share of returns above zero.

A statistic the series does not define (a zero denominator) is written as
`undefined`. Series are made-up, drawn with Python's `random` and basic
arithmetic only, so the inputs do not depend on the platform's libm; each
is written exactly (repr round-trips binary64). The script aborts if an
equity value comes within 1e-9 relative of its running peak without
reaching it, where rounding in another method could order them either way.
Run from the repository root with `just vectors`, or directly:

    uv run crates/moru-quant/tests/vectors/stats.py
"""

import os
import random
from decimal import Decimal as D

import normal

OUTPUT_DIGITS = 25
SEED = 20261213
PSR_BENCHMARKS = [0.0, 0.05, -0.1]
CALMAR_PERIODS = [252.0, 12.0]
TIE_MARGIN = D("1e-9")
# Euler-Mascheroni constant, OEIS A001620.
EULER_GAMMA = D("0.57721566490153286060651209008240243104215933593992")
# (number of trials, variance of their per-period Sharpe ratios)
DSR_TRIALS = [(1, 0.0), (10, 0.0004), (1000, 0.01)]
MAXIMUM_TRIALS = [2, 10, 100, 1000, 10**6, 10**12]
MAXIMUM_VARIANCES = [0.002, 1.0]
# (number of trials, annualized target Sharpe ratio) of the minimum
# backtest length
MINBTL_CASES = [(1, 1.0), (7, 1.0), (45, 1.0), (1000, 0.5), (10**9, 2.5), (2, 1e-3)]


def upper_quantile(tail):
    # x with 1 - Phi(x) = tail, by Newton's method from a float start.
    target = 1 - tail
    x = D(-normal.start_guess(float(tail)))
    while True:
        step = (normal.cdf_series(x) - target) / normal.pdf(x)
        x -= step
        if abs(step) <= D(10) ** -(OUTPUT_DIGITS + 10) * max(abs(x), D(1)):
            return x


def expected_maximum(trials, variance):
    if trials == 1:
        return D(0)
    n = D(trials)
    quantiles = (1 - EULER_GAMMA) * upper_quantile(
        1 / n
    ) + EULER_GAMMA * upper_quantile(1 / (n * D(1).exp()))
    return D(variance).sqrt() * quantiles


def minimum_backtest_length(trials, target):
    # Bailey, Borwein, Lopez de Prado, Zhu, Notices of the AMS 61(5), 2014,
    # Theorem 3.1, eq. (3.2): the expected maximum of N unit-variance trials
    # over the annualized target, squared, in years.
    return (expected_maximum(trials, 1) / D(target)) ** 2


def noisy(rng, n, scale, drift, jump_share, jump):
    """Sum-of-uniforms noise with occasional losses: skewed, fat-tailed."""
    out = []
    for _ in range(n):
        u = rng.random() + rng.random() + rng.random() + rng.random() - 2.0
        r = drift + scale * u
        if rng.random() < jump_share:
            r -= jump * rng.random()
        out.append(r)
    return out


def series(rng):
    return [
        ("two", "simple", [0.01, 0.03]),
        ("small", "log", [0.012, -0.007, 0.004, 0.019, -0.011, 0.002, -0.003]),
        ("skewed_simple", "simple", noisy(rng, 250, 0.01, 0.0008, 0.03, 0.08)),
        ("skewed_log", "log", noisy(rng, 500, 0.02, 0.0005, 0.02, 0.1)),
        ("long_log", "log", noisy(rng, 2000, 0.005, 0.0002, 0.0, 0.0)),
        ("all_up", "simple", [0.001 + 0.01 * rng.random() for _ in range(20)]),
        ("constant", "log", [0.001] * 10),
        ("wipeout", "simple", [0.05, -1.0, 0.1, 0.02]),
    ]


def moments(rs):
    n = len(rs)
    mean = sum(rs) / n
    m = [sum((r - mean) ** k for r in rs) / n for k in (2, 3, 4)]
    return n, mean, m[0], m[1], m[2]


def equity_curve(kind, rs):
    e, out = D(1), []
    for r in rs:
        e = e * (1 + r) if kind == "simple" else e * r.exp()
        out.append(e)
    return out


def drawdown(name, kind, rs):
    peak, deepest, run, longest = D(1), D(0), 0, 0
    curve = equity_curve(kind, rs)
    for e in curve:
        if e >= peak:
            peak, run = e, 0
            continue
        if peak - e < TIE_MARGIN * peak:
            raise SystemExit(f"{name}: equity within {TIE_MARGIN} of its peak")
        run += 1
        longest = max(longest, run)
        deepest = max(deepest, 1 - e / peak)
    return deepest, longest, curve[-1]


def fmt(v):
    if v == 0:
        return "0"
    return format(+v, f".{OUTPUT_DIGITS - 1}e")


def statistics(name, kind, values):
    rs = [D(v) for v in values]
    n, mean, m2, m3, m4 = moments(rs)
    sd = (sum((r - mean) ** 2 for r in rs) / (n - 1)).sqrt()
    lines = [("mean", fmt(mean)), ("std_dev", fmt(sd))]
    defined = m2 > 0
    g3 = m3 / (m2 * m2.sqrt()) if defined else None
    g4 = m4 / (m2 * m2) if defined else None
    lines.append(("skewness", fmt(g3) if defined else "undefined"))
    lines.append(("excess_kurtosis", fmt(g4 - 3) if defined else "undefined"))
    sharpe = mean / sd if defined else None
    lines.append(("sharpe_ratio", fmt(sharpe) if defined else "undefined"))
    for benchmark in PSR_BENCHMARKS:
        value = "undefined"
        if defined:
            radicand = 1 - g3 * sharpe + (g4 - 1) / 4 * sharpe * sharpe
            if radicand > 0:
                z = (sharpe - D(benchmark)) * D(n - 1).sqrt() / radicand.sqrt()
                value = fmt(normal.cdf_series(z))
        lines.append((f"probabilistic_sharpe_ratio {benchmark!r}", value))
    for trials, variance in DSR_TRIALS:
        value = "undefined"
        if defined:
            radicand = 1 - g3 * sharpe + (g4 - 1) / 4 * sharpe * sharpe
            if radicand > 0:
                threshold = expected_maximum(trials, variance)
                z = (sharpe - threshold) * D(n - 1).sqrt() / radicand.sqrt()
                value = fmt(normal.cdf_series(z))
        lines.append((f"deflated_sharpe_ratio {trials} {variance!r}", value))
    downside = sum(min(r, D(0)) ** 2 for r in rs) / n
    lines.append(
        (
            "sortino_ratio",
            fmt(mean / downside.sqrt()) if downside > 0 else "undefined",
        )
    )
    deepest, longest, final = drawdown(name, kind, rs)
    lines.append(("max_drawdown", fmt(deepest)))
    lines.append(("max_drawdown_duration", str(longest)))
    for periods in CALMAR_PERIODS:
        value = "undefined"
        if deepest > 0:
            value = fmt((final ** (D(periods) / n) - 1) / deepest)
        lines.append((f"calmar_ratio {periods!r}", value))
    hits = sum(1 for r in rs if r > 0)
    lines.append(("hit_rate", fmt(D(hits) / n)))
    return lines


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    rng = random.Random(SEED)
    with open(os.path.join(here, "stats.txt"), "w") as out:
        out.write(
            "# stats references; generated by stats.py in this directory\n"
            "# (decimal arithmetic from each source's formula).\n"
            "# series <name> <simple|log> <returns...>\n"
            "# <name> <statistic> [<arguments...>] <value|undefined>\n"
            "# expected_maximum_sharpe <trials> <variance> <value>\n"
            "# minimum_backtest_length <trials> <target> <years>\n"
        )
        out.writelines(
            f"expected_maximum_sharpe {trials} {variance!r} {fmt(expected_maximum(trials, variance))}\n"
            for trials in MAXIMUM_TRIALS
            for variance in MAXIMUM_VARIANCES
        )
        out.writelines(
            f"minimum_backtest_length {trials} {target!r} {fmt(minimum_backtest_length(trials, target))}\n"
            for trials, target in MINBTL_CASES
        )
        for name, kind, values in series(rng):
            out.write(f"series {name} {kind} {' '.join(repr(v) for v in values)}\n")
            out.writelines(
                f"{name} {statistic} {value}\n"
                for statistic, value in statistics(name, kind, values)
            )


if __name__ == "__main__":
    main()
