# shellcheck shell=bash disable=SC2034 # read by the scripts that source this file
# The test runs `just test`, `just coverage` and `just test-target` share
# (sourced, not run): every feature, the lockfile as committed, and under
# nextest a run that finds no test passes, as cargo test's does (test.sh: not with
# arguments).
#   nextest_flags, cargo_test_flags   the arguments after `nextest run` /
#       `llvm-cov nextest`, and after `test` / `llvm-cov`
#   has_nextest                       cargo-nextest, an optional tool, is
#       installed
nextest_flags=(--workspace --all-features --locked --no-tests=pass)
cargo_test_flags=(--workspace --all-features --locked)
has_nextest() { cargo nextest --version >/dev/null 2>&1; }
