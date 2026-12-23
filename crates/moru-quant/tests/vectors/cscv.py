#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Generate the CSCV reference vectors in this directory.

The probability of backtest overfitting is computed by the procedure of
Bailey, Borwein, Lopez de Prado and Zhu (J. of Computational Finance 20(4),
2017), independently of the Rust implementation, which summarizes each
block and merges the summaries:

- the T periods are cut into S blocks, block s holding periods
  s T // S to (s + 1) T // S;
- for every choice of S/2 blocks (itertools.combinations, lexicographic),
  the in-sample half is those blocks and the out-of-sample half the rest;
- each trial's Sharpe ratio over a half is mean / sd (sample sd, n - 1) of
  its returns over the half's periods, concatenated, in decimal arithmetic;
- trials the case marks as copies (one strategy, also at another leverage,
  whose Sharpe ratio is the same in exact arithmetic) take the metric of
  the first of them, so they tie exactly, as the library ties metrics that
  differ by rounding;
- the trial with the highest in-sample Sharpe ratio (lowest index among
  equal ones) is selected; its out-of-sample rank is 1 + the number of
  trials with a lower out-of-sample Sharpe ratio, w = rank / (N + 1), and
  lambda = ln(w / (1 - w)); the combination is overfit when lambda <= 0;
- PBO = overfit combinations / all combinations, written as both counts.

Returns are made-up, drawn with Python's `random` and basic arithmetic only,
so the inputs do not depend on the platform's libm; each is written exactly
(repr round-trips binary64). The script aborts if two trials that are not
copies of each other have Sharpe ratios over a half within 1e-9 relative,
where rounding in another method could order them either way.
Run from the repository root with `just vectors`, or directly:

    uv run crates/moru-quant/tests/vectors/cscv.py
"""

import decimal
import itertools
import os
import random
from decimal import Decimal as D

decimal.getcontext().prec = 50

SEED = 20261214
TIE_MARGIN = D("1e-9")


def noise(rng, scale, drift=0.0):
    # Irwin-Hall: a sum of 12 uniforms less 6 has mean 0 and variance 1.
    return drift + scale * (sum(rng.random() for _ in range(12)) - 6.0)


def sharpe(values):
    n = len(values)
    mean = sum(values) / n
    sd = (sum((v - mean) ** 2 for v in values) / (n - 1)).sqrt()
    if sd == 0:
        raise SystemExit("constant half")
    return mean / sd


def half_sharpes(rows, periods, blocks, chosen):
    bounds = [
        (s * periods // blocks, (s + 1) * periods // blocks) for s in range(blocks)
    ]
    result = []
    for row in rows:
        values = [row[i] for s in chosen for i in range(*bounds[s])]
        result.append(sharpe(values))
    return result


def check_ties(name, values, copies):
    for i, j in itertools.combinations(range(len(values)), 2):
        if copies[i] == copies[j]:
            continue
        a, b = values[i], values[j]
        if abs(a - b) <= TIE_MARGIN * max(abs(a), abs(b)):
            raise SystemExit(f"{name}: trials {i} and {j} nearly tie: {a} {b}")


def tie_copies(values, copies):
    return [values[copies.index(copy)] for copy in copies]


def pbo(name, rows, periods, blocks, copies):
    trials = len(rows)
    overfit = 0
    # Combinations whose verdict the tie rule decides: with ties counted
    # as below the selected trial, they would not be overfit.
    tie_decided = 0
    combinations = list(itertools.combinations(range(blocks), blocks // 2))
    for chosen in combinations:
        rest = [s for s in range(blocks) if s not in chosen]
        in_sample = half_sharpes(rows, periods, blocks, chosen)
        out_of_sample = half_sharpes(rows, periods, blocks, rest)
        check_ties(name, in_sample, copies)
        check_ties(name, out_of_sample, copies)
        in_sample = tie_copies(in_sample, copies)
        out_of_sample = tie_copies(out_of_sample, copies)
        best = max(in_sample)
        selected = in_sample.index(best)
        target = out_of_sample[selected]
        rank = 1 + sum(1 for x in out_of_sample if x < target)
        w = D(rank) / D(trials + 1)
        if (w / (1 - w)).ln() <= 0:
            overfit += 1
            tied = sum(1 for x in out_of_sample if x == target) - 1
            if 2 * (rank + tied) > trials + 1:
                tie_decided += 1
    if len(set(copies)) < len(copies) and tie_decided == 0:
        raise SystemExit(f"{name}: no verdict depends on the tie rule")
    return overfit, len(combinations)


def matrices(rng):
    # name, trials, periods, blocks, returns (trial-major rows), copies
    def plain(trials, periods, scale, drifts=None):
        drifts = drifts or [0.0] * trials
        return [
            [noise(rng, scale, drifts[t]) for _ in range(periods)]
            for t in range(trials)
        ]

    rows = plain(8, 64, 0.01)
    yield "noise", 64, 8, rows, list(range(8))
    drifts = [0.0] * 10
    drifts[3] = 0.004
    rows = plain(10, 60, 0.01, drifts)
    yield "skilled_uneven", 60, 8, rows, list(range(10))
    rows = plain(50, 40, 0.02)
    yield "many_trials", 40, 10, rows, list(range(50))
    # Trial 4 is a copy of trial 2, which has a small edge, so a selected
    # trial often ties with its copy out-of-sample.
    rows = plain(6, 36, 0.01, [0.0, 0.0, 0.0015, 0.0, 0.0, 0.0])
    rows[4] = list(rows[2])
    yield "copies", 36, 6, rows, [0, 1, 2, 3, 2, 5]
    rows = plain(3, 4, 0.01)
    yield "minimal", 4, 2, rows, list(range(3))
    rows = plain(5, 48, 0.01, [0.001, -0.001, 0.0, 0.002, 0.0])
    yield "sixteen", 48, 16, rows, list(range(5))
    # Good in the first half of the periods, bad in the second, by an
    # amount that differs per trial: selection in-sample tends to overfit.
    rows = []
    for t in range(12):
        tilt = 0.001 * (t + 1)
        rows.append([noise(rng, 0.01, tilt if p < 40 else -tilt) for p in range(80)])
    yield "reversal", 80, 4, rows, list(range(12))
    # Trials 1 and 3 are trial 0 at 3 and 0.7 times its leverage: equal
    # Sharpe ratios up to the rounding of the returns.
    rows = plain(5, 64, 0.01, [0.0015, 0.0, 0.0, 0.0, 0.0])
    rows[1] = [3.0 * v for v in rows[0]]
    rows[3] = [0.7 * v for v in rows[0]]
    yield "leverages", 64, 8, rows, [0, 0, 2, 0, 4]


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    rng = random.Random(SEED)
    with open(os.path.join(here, "cscv.txt"), "w") as out:
        out.write(
            "# CSCV references; generated by cscv.py in this directory\n"
            "# (decimal arithmetic from the source's procedure).\n"
            "# cscv <name> <trials> <periods> <blocks> <overfit> <combinations> "
            "<returns, trial-major...>\n"
        )
        for name, periods, blocks, rows, copies in matrices(rng):
            decimal_rows = [[D(v) for v in row] for row in rows]
            overfit, combinations = pbo(name, decimal_rows, periods, blocks, copies)
            values = " ".join(repr(v) for row in rows for v in row)
            out.write(
                f"cscv {name} {len(rows)} {periods} {blocks} {overfit} {combinations} {values}\n"
            )


if __name__ == "__main__":
    main()
