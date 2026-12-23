#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy==2.5.5", "scipy==1.18.1"]
# ///
"""Generate the hierarchical-risk-parity reference vectors in this directory.

The weights follow the source's own reference code: M. Lopez de Prado,
"Building diversified portfolios that outperform out-of-sample", J. of
Portfolio Management 42(4), 2016 (SSRN 2708678, version of 2016-05-23),
Appendix A.3, ported to Python 3 with lists in place of pandas:

- correlDist: d = sqrt((1 - rho) / 2) from the correlation matrix;
- scipy.cluster.hierarchy.linkage(d, 'single'): with the k x k matrix d
  passed as k observations, scipy takes the Euclidean distance between
  its rows, the paper's "distance of distances", then links them by single
  linkage (stage 1);
- getQuasiDiag: the order of the leaves, each cluster replaced by its two
  constituents in the linkage's order (stage 2);
- getRecBipart with getClusterVar and getIVP: recursive bisection of that
  order, each half's variance that of its inverse-variance portfolio, the
  weight split by 1 - V1 / (V1 + V2) (stage 3).

The Rust implementation clusters and orders the assets with its own code.
Covariance matrices are made-up factor models B B' + diag(D), drawn with
Python's `random` and basic arithmetic only, written exactly (repr
round-trips binary64) and exactly symmetric; the script aborts if two
distances of distances are within 1e-9 of each other, where rounding could
order the merges either way. Run from the repository root with
`just vectors`, or directly:

    uv run crates/moru-quant/tests/vectors/hrp.py
"""

import os
import random
import warnings
from itertools import pairwise

import numpy as np
import scipy.cluster.hierarchy as sch
from scipy.cluster.hierarchy import ClusterWarning
from scipy.spatial.distance import pdist

SEED = 20261214
TIE_MARGIN = 1e-9


def factor_covariance(rng, k, factors, scale):
    loadings = [
        [scale * (rng.random() - 0.3) for _ in range(factors)] for _ in range(k)
    ]
    idiosyncratic = [scale * scale * (0.1 + rng.random()) for _ in range(k)]
    matrix = [[0.0] * k for _ in range(k)]
    for i in range(k):
        for j in range(i, k):
            value = sum(a * b for a, b in zip(loadings[i], loadings[j]))
            if i == j:
                value += idiosyncratic[i]
            matrix[i][j] = matrix[j][i] = value
    return matrix


def matrices(rng):
    return [
        ("one", [[0.04]]),
        ("pair", [[0.04, 0.006], [0.006, 0.01]]),
        # The correlations of the source's Examples 1-6, (1, .7, .2; .7, 1,
        # -.2; .2, -.2, 1), with volatilities 0.2, 0.1 and 0.3.
        ("paper", [[0.04, 0.014, 0.012], [0.014, 0.01, -0.006], [0.012, -0.006, 0.09]]),
        ("factor6", factor_covariance(rng, 6, 2, 0.1)),
        ("factor10", factor_covariance(rng, 10, 3, 0.05)),
        ("factor25", factor_covariance(rng, 25, 4, 0.02)),
    ]


def correl_dist(corr):
    return ((1 - corr) / 2.0) ** 0.5


def get_ivp(cov):
    ivp = 1.0 / np.diag(cov)
    return ivp / ivp.sum()


def get_cluster_var(cov, items):
    sub = cov[np.ix_(items, items)]
    w = get_ivp(sub).reshape(-1, 1)
    return float((w.T @ sub @ w)[0, 0])


def get_quasi_diag(link):
    link = link.astype(int)
    count = link[-1, 3]
    order = [link[-1, 0], link[-1, 1]]
    while max(order) >= count:
        expanded = []
        for item in order:
            if item >= count:
                expanded += [link[item - count, 0], link[item - count, 1]]
            else:
                expanded.append(item)
        order = expanded
    return [int(i) for i in order]


def get_rec_bipart(cov, order):
    w = {i: 1.0 for i in order}
    clusters = [order]
    while clusters:
        clusters = [
            c[a:b]
            for c in clusters
            for a, b in ((0, len(c) // 2), (len(c) // 2, len(c)))
            if len(c) > 1
        ]
        for i in range(0, len(clusters), 2):
            first, second = clusters[i], clusters[i + 1]
            v1, v2 = get_cluster_var(cov, first), get_cluster_var(cov, second)
            alpha = 1 - v1 / (v1 + v2)
            for j in first:
                w[j] *= alpha
            for j in second:
                w[j] *= 1 - alpha
    return w


def hrp(matrix):
    k = len(matrix)
    if k == 1:
        return [1.0]
    cov = np.array(matrix)
    sd = np.sqrt(np.diag(cov))
    corr = cov / np.outer(sd, sd)
    # pandas' corr(), which the source's code uses, has exactly 1 on the
    # diagonal; the quotient can round to 1 + ulp, whose distance is NaN.
    np.fill_diagonal(corr, 1.0)
    dist = correl_dist(corr)
    gaps = sorted(pdist(dist))
    if any(b - a < TIE_MARGIN for a, b in pairwise(gaps)):
        raise SystemExit("two distances of distances are within the tie margin")
    with warnings.catch_warnings():
        # scipy warns that a square matrix looks like a distance matrix;
        # the source passes it as observations on purpose (its rows are the
        # vectors whose distances stage 1 takes).
        warnings.simplefilter("ignore", ClusterWarning)
        link = sch.linkage(dist, "single")
    w = get_rec_bipart(cov, get_quasi_diag(link))
    return [w[i] for i in range(k)]


def main():
    rng = random.Random(SEED)
    lines = [
        "# hierarchical-risk-parity references; generated by hrp.py in this directory",
        "# (the source's reference code, Appendix A.3, with scipy's single linkage).",
        "# matrix <name> <k> <k*k entries, row-major>",
        "# <name> hierarchical_risk_parity <k weights>",
        "# tolerance: absolute 1e-13 on weights",
    ]
    for name, matrix in matrices(rng):
        k = len(matrix)
        lines.append(
            f"matrix {name} {k} " + " ".join(repr(v) for row in matrix for v in row)
        )
        lines.append(
            f"{name} hierarchical_risk_parity "
            + " ".join(repr(float(v)) for v in hrp(matrix))
        )
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "hrp.txt")
    with open(path, "w", encoding="utf-8") as out:
        out.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
