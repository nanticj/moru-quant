#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Generate the Reality Check reference vectors in this directory.

The Reality Check p-value is computed by the procedure of H. White, "A
reality check for data snooping", Econometrica 68(5), 2000, independently
of the Rust implementation:

- V = max_k mean_k of the relative performance (p. 1102), and for each
  replication V* = max_k (mean*_k - mean_k), mean*_k the mean of model k's
  values at the resampled periods (p. 1104); the p-value is 1 - M/N with
  M = #{V* <= V} (p. 1110). Both are compared unscaled by sqrt(n), as the
  library does, which orders them the same way. Means are exact rationals
  (fractions.Fraction of each binary64 value).
- The resampled periods are the library's documented bootstrap, written
  here from its definitions, not from its code: replication i takes the
  Philox4x32-10 stream i under the seed (counter [block lo, block hi,
  stream lo, stream hi], key [seed lo, seed hi], 64-bit words high half
  first); a start is a word reduced modulo n after rejecting words below
  2^64 mod n; a uniform is (word >> 11) / 2^53. Stationary: White's
  algorithm (p. 1104): the first index is a start, and each later one is a
  new start if a uniform is below q = 1 / mean block length (the binary64
  quotient), and the next index, wrapping to 0, otherwise. Circular block:
  consecutive blocks of the block length, each from a new start, wrapping
  to 0, the last one cut.
- Philox4x32-10 is written from random123:include/Random123/philox.h (round
  multipliers 0xD2511F53 and 0xCD9E8D57, key increments 0x9E3779B9 and
  0xBB67AE85, key bumped before every round after the first) and checked here against
  three known answers of random123:tests/kat_vectors (commit
  9545ff6413f2 of github.com/DEShawResearch/random123, read 2026-12-13).

Relative performance is made-up, drawn with Python's `random` and basic
arithmetic only, so the inputs do not depend on the platform's libm; each
is written exactly (repr round-trips binary64). The script aborts if a
replication's V* is within 1e-9 of the largest magnitude of the values
from V, where rounding in another method could order them either way.
Run from the repository root with `just vectors`, or directly:

    uv run crates/moru-quant/tests/vectors/reality_check.py
"""

import os
import random
from fractions import Fraction

SEED = 20261215
TIE_MARGIN = Fraction(1, 10**9)
MASK32 = 0xFFFFFFFF
MASK64 = 0xFFFFFFFFFFFFFFFF

M0, M1 = 0xD2511F53, 0xCD9E8D57
W0, W1 = 0x9E3779B9, 0xBB67AE85

KNOWN_ANSWERS = [
    ([0, 0, 0, 0], [0, 0], [0x6627E8D5, 0xE169C58D, 0xBC57AC4C, 0x9B00DBD8]),
    (
        [MASK32] * 4,
        [MASK32] * 2,
        [0x408F276D, 0x41C83B0E, 0xA20BC7C6, 0x6D5451FD],
    ),
    (
        [0x243F6A88, 0x85A308D3, 0x13198A2E, 0x03707344],
        [0xA4093822, 0x299F31D0],
        [0xD16CFE09, 0x94FDCCEB, 0x5001E420, 0x24126EA1],
    ),
]


def philox4x32_10(counter, key):
    c0, c1, c2, c3 = counter
    k0, k1 = key
    for round_ in range(10):
        if round_ > 0:
            k0 = (k0 + W0) & MASK32
            k1 = (k1 + W1) & MASK32
        p0 = M0 * c0
        p1 = M1 * c2
        c0, c1, c2, c3 = (
            (p1 >> 32) ^ c1 ^ k0,
            p1 & MASK32,
            (p0 >> 32) ^ c3 ^ k1,
            p0 & MASK32,
        )
    return [c0, c1, c2, c3]


class Stream:
    def __init__(self, seed, stream):
        self.key = [seed & MASK32, seed >> 32]
        self.stream = [stream & MASK32, stream >> 32]
        self.block = 0
        self.words = []

    def u32(self):
        if not self.words:
            counter = [self.block & MASK32, self.block >> 32, *self.stream]
            self.words = philox4x32_10(counter, self.key)
            self.block += 1
        return self.words.pop(0)

    def u64(self):
        high = self.u32()
        return (high << 32) | self.u32()

    def uniform(self):
        return Fraction(self.u64() >> 11, 2**53)

    def below(self, bound):
        threshold = (2**64 - bound) % bound
        while True:
            word = self.u64()
            if word >= threshold:
                return word % bound


def resample(n, scheme, parameter, seed, stream):
    rng = Stream(seed, stream)
    out = []
    if scheme == "stationary":
        q = Fraction(1.0 / parameter)
        for t in range(n):
            if t > 0 and rng.uniform() >= q:
                out.append((out[-1] + 1) % n)
            else:
                out.append(rng.below(n))
    else:
        while len(out) < n:
            index = rng.below(n)
            for _ in range(min(parameter, n - len(out))):
                out.append(index)
                index = (index + 1) % n
    return out


def reality_check(name, rows, scheme, parameter, replications, seed):
    n = len(rows[0])
    exact = [[Fraction(v) for v in row] for row in rows]
    means = [sum(row) / n for row in exact]
    best = max(means)
    scale = max(abs(v) for row in exact for v in row)
    exceeding = 0
    for i in range(replications):
        u = resample(n, scheme, parameter, seed, i)
        resampled = max(
            sum(row[t] for t in u) / n - mean for row, mean in zip(exact, means)
        )
        if abs(resampled - best) <= TIE_MARGIN * scale:
            raise SystemExit(f"{name}: replication {i} nearly ties V")
        exceeding += resampled > best
    return exceeding


def noise(rng, scale, drift=0.0):
    # Irwin-Hall: a sum of 12 uniforms less 6 has mean 0 and variance 1.
    return drift + scale * (sum(rng.random() for _ in range(12)) - 6.0)


def cases(rng):
    # name, rows (model-major), scheme, parameter, replications, seed
    def rows(models, periods, scale, drifts=None):
        drifts = drifts or [0.0] * models
        return [
            [noise(rng, scale, drifts[k]) for _ in range(periods)]
            for k in range(models)
        ]

    yield "noise", rows(5, 60, 0.01), "stationary", 4.0, 400, 11
    yield "edge", rows(3, 80, 0.01, [0.0, 0.004, -0.001]), "circular", 5, 300, 12
    yield "iid", rows(4, 40, 0.02), "stationary", 1.0, 250, 13
    yield "long", rows(2, 50, 0.01, [0.001, 0.0]), "stationary", 1e6, 200, 14
    yield "whole", rows(3, 30, 0.01), "circular", 30, 150, 2**64 - 1
    yield "single", rows(1, 2, 0.01, [0.002]), "circular", 1, 64, 0


def main():
    for counter, key, expected in KNOWN_ANSWERS:
        if philox4x32_10(counter, key) != expected:
            raise SystemExit(f"Philox known answer failed for {counter} {key}")
    rng = random.Random(SEED)
    lines = [
        "# Reality Check references; generated by reality_check.py in this",
        "# directory (exact rationals from the source's procedure).",
        (
            "# reality_check <name> <models> <periods> <scheme> <parameter>"
            " <replications> <seed> <exceeding> <values, model-major...>"
        ),
    ]
    for name, rows, scheme, parameter, replications, seed in cases(rng):
        exceeding = reality_check(name, rows, scheme, parameter, replications, seed)
        values = " ".join(repr(v) for row in rows for v in row)
        lines.append(
            f"reality_check {name} {len(rows)} {len(rows[0])} {scheme} "
            f"{parameter!r} {replications} {seed} {exceeding} {values}"
        )
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "reality_check.txt")
    with open(path, "w", encoding="utf-8") as out:
        out.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
