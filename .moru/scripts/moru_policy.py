"""The shared Rust policy that a member may only tighten, read for
check-moru.py (its header lists what each check holds): the lints, the
overflow checks of release builds and deny.toml
(.moru/rules/rust.md#code, .moru/rules/rust.md#dependencies).
"""

import functools
import re
import tomllib
from collections.abc import Iterator
from pathlib import Path

import moru_regions

# The member's root, above .moru/scripts/.
ROOT = Path(__file__).resolve().parent.parent.parent
STRICTER = ("deny", "forbid")
# clippy takes the first it finds from a crate's directory up, `.clippy.toml`
# before `clippy.toml`, and reads no other.
CLIPPY_FILES = ("clippy.toml", "fuzz/clippy.toml")
SKIP_CRATE = re.compile(
    r"[^\"@]+@[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?"
)
ADVISORY_ID = re.compile(r"RUSTSEC-[0-9]{4}-[0-9]{4}")
LICENSE_CRATE = re.compile(
    r"[A-Za-z0-9_-]+(@[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?)?"
)
EXCEPTION_HEAD = re.compile(r"\s*\[\[\s*licenses\.exceptions\s*\]\]\s*(#.*)?")
SPDX_ID = re.compile(r"[A-Za-z0-9.+-]+( WITH [A-Za-z0-9.+-]+)?")


# Files that cannot be read or are not TOML, with why: each is read once,
# and reported once (check-moru.py's check_rust), whichever checks read it.
UNREADABLE: dict[str, str] = {}


@functools.cache
def load(path: str) -> dict:
    """The TOML file at ROOT/path; empty when it is missing, cannot be read or is not TOML (the last two noted in UNREADABLE)."""
    try:
        return tomllib.loads((ROOT / path).read_text(encoding="utf-8"))
    except FileNotFoundError:
        return {}
    except OSError as error:
        UNREADABLE[path] = f"cannot be read ({error.strerror})"
    except ValueError as error:
        UNREADABLE[path] = f"not readable as TOML ({error})"
    return {}


def lint_level(value: object) -> tuple[object, object]:
    """A lint's (level, priority), whether written `"deny"` or `{ level = "deny", priority = 1 }`."""
    if isinstance(value, dict):
        return value.get("level"), value.get("priority", 0)
    return value, 0


def keys(data: object, prefix: str = "") -> Iterator[tuple[str, object]]:
    """Every (dotted key, value) in a parsed TOML document, at any depth."""
    if isinstance(data, dict):
        for key, value in data.items():
            dotted = f"{prefix}.{key}" if prefix else key
            yield dotted, value
            yield from keys(value, dotted)
    elif isinstance(data, list):
        for i, value in enumerate(data):
            yield from keys(value, f"{prefix}[{i}]")


def show(value: object) -> str:
    """A TOML value as it would be written."""
    if isinstance(value, bool):
        return str(value).lower()
    if isinstance(value, str):
        return f'"{value}"'
    return str(value)


def lints_region() -> bytes:
    """The moru:lints region of the root Cargo.toml; empty without one."""
    try:
        return moru_regions.region(
            (ROOT / "Cargo.toml").read_bytes(), "Cargo.toml", "lints"
        )
    except FileNotFoundError:
        return b""


def lint_problems(
    manifests: list[str], configs: list[str], clippy: list[str]
) -> list[str]:
    """Lints lowered anywhere: the shared levels, crate tables, rustflags, clippy.toml."""
    problems: list[str] = []
    try:
        shared = tomllib.loads(lints_region().decode())
    except ValueError:
        shared = {}  # an edited region is reported as differing from moru
    shared_lints = shared.get("workspace", {}).get("lints", {})
    root_lints = load("Cargo.toml").get("workspace", {}).get("lints", {})
    for group, lints in root_lints.items():
        for lint, level in lints.items() if isinstance(lints, dict) else [("", lints)]:
            name = f"workspace.lints.{group}" + (f".{lint}" if lint else "")
            base = shared_lints.get(group, {})
            if isinstance(base, dict) and lint in base:
                if lint_level(base[lint]) != lint_level(level):
                    problems.append(
                        f"Cargo.toml: {name} = {show(level)} (moru's level: {show(base[lint])})"
                    )
            elif lint_level(level)[0] not in STRICTER:
                problems.append(f"Cargo.toml: {name} = {show(level)}")
    for path in manifests:
        lints = load(path).get("lints")
        if lints is not None and not (
            isinstance(lints, dict)
            and lints.keys() == {"workspace"}
            and lints["workspace"] is True
        ):
            problems.append(f"{path}: [lints] = {show(lints)}")
    for path in configs:
        problems += [
            f"{path}: {key}"
            for key, _ in keys(load(path))
            if key.rsplit(".", 1)[-1] == "rustflags"
        ]
    for path in clippy:
        if path not in CLIPPY_FILES:
            problems.append(
                f"{path}: clippy can read it instead of the root clippy.toml, dropping that one's settings; move its settings there"
            )
        for key, value in load(path).items():
            if key.startswith("allow-") and value is True:
                problems.append(f"{path}: {key} = true")
    return problems


def overflow_problems(manifests: list[str], configs: list[str]) -> list[str]:
    """Anything that would let a release build wrap on integer overflow."""
    problems: list[str] = []
    release = load("Cargo.toml").get("profile", {}).get("release", {})
    if release.get("overflow-checks") is not True and "Cargo.toml" not in UNREADABLE:
        problems.append(
            'Cargo.toml: no "overflow-checks = true" under [profile.release]'
        )
    for path in manifests + configs:
        for key, value in keys(load(path)):
            if key.rsplit(".", 1)[-1] == "overflow-checks" and value is not True:
                problems.append(f"{path}: {key} = {show(value)}")
    return problems


def differences(actual: object, shared: object, prefix: str = "") -> list[str]:
    """The dotted keys at which two parsed TOML documents differ (a missing
    table counts as an empty one)."""
    if isinstance(actual, dict) and isinstance(shared, dict):
        found: list[str] = []
        for key in sorted(actual.keys() | shared.keys()):
            dotted = f"{prefix}.{key}" if prefix else key
            found += differences(actual.get(key, {}), shared.get(key, {}), dotted)
        return found
    return [] if actual == shared else [prefix]


def deny_problems(*, private: bool) -> list[str]:
    """What deny.toml adds to the moru:deny region, anywhere in the file,
    beyond the allowed `[[bans.skip]]` and `[[advisories.ignore]]` entries
    and, in a private repository, `[[licenses.exceptions]]`."""
    data = (ROOT / "deny.toml").read_bytes()
    region = moru_regions.region(data, "deny.toml", "deny")
    if not region:
        return []  # a missing region is reported as differing from moru
    try:
        full = tomllib.loads(data.decode())
        shared = tomllib.loads(region.decode())
    except ValueError as error:
        UNREADABLE["deny.toml"] = f"not readable as TOML ({error})"
        return []
    problems: list[str] = []
    allowed = {
        "bans": ("skip", "crate", SKIP_CRATE),
        "advisories": ("ignore", "id", ADVISORY_ID),
    }
    for table, (array, field, pattern) in allowed.items():
        section = full.get(table)
        added = section.pop(array, []) if isinstance(section, dict) else []
        for i, entry in enumerate(added if isinstance(added, list) else [added]):
            ok = (
                isinstance(entry, dict)
                and set(entry) == {field, "reason"}
                and isinstance(entry[field], str)
                and pattern.fullmatch(entry[field])
                and isinstance(entry["reason"], str)
                and entry["reason"]
            )
            if not ok:
                problems.append(
                    f"[[{table}.{array}]] #{i + 1} needs one {field} and one reason: {show(entry)}"
                )
    licenses = full.get("licenses")
    exceptions = licenses.get("exceptions") if isinstance(licenses, dict) else None
    if exceptions is not None and isinstance(licenses, dict):
        del licenses["exceptions"]
        if not private:
            problems.append(
                "[[licenses.exceptions]]: only a private repository (visibility = private) adds them"
            )
        elif not isinstance(exceptions, list):
            problems.append(
                "licenses.exceptions: write each as a [[licenses.exceptions]] table"
            )
        else:
            # cargo-deny takes no `reason` key here (0.22.2: unexpected-keys),
            # so the reason is the comment line above each table.
            lines = data.decode().split("\n")
            heads = [
                i
                for i, line in enumerate(lines)
                if EXCEPTION_HEAD.fullmatch(line.rstrip("\r"))
            ]
            for number, entry in enumerate(exceptions, 1):
                head = heads[number - 1] if number <= len(heads) else None
                ok = (
                    isinstance(entry, dict)
                    and set(entry) == {"crate", "allow"}
                    and isinstance(entry["crate"], str)
                    and LICENSE_CRATE.fullmatch(entry["crate"])
                    and isinstance(entry["allow"], list)
                    and entry["allow"]
                    and all(
                        isinstance(name, str) and SPDX_ID.fullmatch(name)
                        for name in entry["allow"]
                    )
                    and head is not None
                    and head > 0
                    and lines[head - 1].startswith("# ")
                    and lines[head - 1][2:].strip()
                    # The region's end marker is not a reason.
                    and not lines[head - 1].startswith(("# >>> moru:", "# <<< moru:"))
                )
                if not ok:
                    problems.append(
                        f"[[licenses.exceptions]] #{number} needs a '# <reason>' line right above it, one crate "
                        f"and a list of licenses in allow: {show(entry)}"
                    )
    problems += [
        f"{key}: differs from the moru:deny region" for key in differences(full, shared)
    ]
    return problems
