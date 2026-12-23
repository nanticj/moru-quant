#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Read a machine's resources.conf for guard.sh (its keys and defaults are
in guard.sh's header), with the line reader of moru.conf (moru_conf.py).

    .moru/scripts/moru_resources.py <resources.conf>

Prints bash assignments for guard.sh to evaluate: each key the file sets,
and `seen`, the keys set, between spaces. Exit 2, with the file and line,
on a malformed line, an unknown key, a value out of range or a key set
twice.
"""

import shlex
import sys
from pathlib import Path

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_conf  # type: ignore

YES_NO = (r"yes|no", "must be yes or no")
ZERO_OR_SIZE = (rf"0|{moru_conf.SIZE}", "must be 0 or <n>M / <n>G")
SIZE = (moru_conf.SIZE, "must be <n>M or <n>G")
# Each key: the pattern its value must match, and the error's description.
VALUES = {
    "memory_max": (rf"[1-9][0-9]?%|{moru_conf.SIZE}", "must be 1%-99% or <n>M / <n>G"),
    "swap_max": ZERO_OR_SIZE,
    "memory_per_job": SIZE,
    "test_memory_max": SIZE,
    "min_free_disk": SIZE,
    "min_free_disk_running": ZERO_OR_SIZE,
    "nice": (r"1?[0-9]", "must be 0-19"),
    "oom_score_adj": (r"0|[1-9][0-9]{0,2}|1000", "must be 0-1000"),
    "require_memory_cap": YES_NO,
    "queue": YES_NO,
    "queue_wait": (r"[1-9][0-9]{0,5}", "must be 1-999999 seconds"),
}


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print("usage: moru_resources.py <resources.conf>", file=sys.stderr)
        return 2
    path = Path(argv[0])
    seen: set[str] = set()
    out = []
    try:
        for n, key, value, _ in moru_conf.settings(path, str(path)):
            moru_conf.check_value(
                f"{path}:{n}", key, value, VALUES, known=tuple(VALUES), seen=seen
            )
            out.append(f"{key}={shlex.quote(value)}")
    except moru_conf.ConfError as error:
        print(f"guard: {error}", file=sys.stderr)
        return 2
    except OSError as error:
        print(f"guard: cannot read {path} ({error.strerror})", file=sys.stderr)
        return 2
    out.append(f"seen={shlex.quote(' ' + ' '.join(sorted(seen)) + ' ')}")
    print("\n".join(out))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
