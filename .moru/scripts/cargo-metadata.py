#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Read the workspace from `cargo metadata --format-version 1 --no-deps`
on standard input, parsed as JSON, for the bash scripts that need a fact
from it (has-lib.sh, lint.sh, min-versions.sh, semver.sh): matching its text
would also match the same words in a package's own `metadata` table or a
string. direct-versions needs the whole output, without `--no-deps`.

    cargo metadata … | .moru/scripts/cargo-metadata.py has-target lib|doc
    cargo metadata … | .moru/scripts/cargo-metadata.py direct-deps
    cargo metadata … | .moru/scripts/cargo-metadata.py direct-versions
    cargo metadata … | .moru/scripts/cargo-metadata.py published-libs
    cargo metadata … | .moru/scripts/cargo-metadata.py named-targets

has-target: `yes` when a workspace crate has a target of these kinds,
nothing when none has. lib: any library crate type; doc: one cargo
doctests (lib, rlib, proc-macro; not dylib, cdylib or staticlib).
direct-deps: `<crate>\t<requirement>`, sorted and unique, for each
registry crate a workspace crate lists as a normal or build dependency.
direct-versions: `<crate>\t<version>`, sorted and unique, of each registry
crate a workspace crate is built with as such a dependency.
published-libs: the name of each workspace crate with a library target
that may be published to crates.io (no `publish = false`, and a `publish`
list, if any, names `crates-io`), sorted.
named-targets: for each workspace crate with targets `--all-targets` may
leave out, the cargo arguments that name them, separated by tabs: a line
for its default features, without the targets that have
`required-features` (cargo refuses to build one by name without them),
and a line for all features. They are the tests with `test = false`, and
every benchmark, since cargo's metadata does not show `bench = false`.
Exit 2 on a usage error or input that is not cargo's metadata.
"""

import json
import sys

EXIT_USAGE = 2
KINDS = {
    "lib": {"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"},
    "doc": {"lib", "rlib", "proc-macro"},
}
REGISTRY_PREFIXES = ("registry+", "sparse+")
CRATES_IO = "crates-io"
USAGE = "usage: cargo-metadata.py has-target lib|doc | direct-deps | direct-versions | published-libs | named-targets  (cargo metadata JSON on standard input)"


def has_target(packages: list[dict], kinds: set[str]) -> bool:
    """Whether a package has a target of one of these kinds."""
    return any(
        kinds & set(target["kind"])
        for package in packages
        for target in package["targets"]
    )


def direct_deps(packages: list[dict]) -> list[str]:
    """`<crate>\t<requirement>` of each registry crate a package lists as a
    normal (`kind` null) or build dependency, sorted and unique."""
    return sorted(
        {
            f"{dep['name']}\t{dep['req']}"
            for package in packages
            for dep in package["dependencies"]
            if dep["kind"] in (None, "build")
            and (dep["source"] or "").startswith(REGISTRY_PREFIXES)
        }
    )


def direct_versions(metadata: dict) -> list[str]:
    """`<crate>\t<version>` of each registry crate the workspace's crates
    resolve a normal or build dependency to, sorted and unique."""
    packages = {package["id"]: package for package in metadata["packages"]}
    members = set(metadata["workspace_members"])
    used = {
        dep["pkg"]
        for node in metadata["resolve"]["nodes"]
        if node["id"] in members
        for dep in node["deps"]
        if any(kind["kind"] in (None, "build") for kind in dep["dep_kinds"])
    }
    return sorted(
        f"{packages[crate]['name']}\t{packages[crate]['version']}"
        for crate in used
        if (packages[crate]["source"] or "").startswith(REGISTRY_PREFIXES)
    )


def published_libs(packages: list[dict]) -> list[str]:
    """Names of the packages with a library target that may be published to
    crates.io: cargo gives `publish` as null for any registry, and as a
    list of registries otherwise (empty for `publish = false`)."""
    return sorted(
        package["name"]
        for package in packages
        if (package["publish"] is None or CRATES_IO in package["publish"])
        and has_target([package], KINDS["lib"])
    )


def named_targets(packages: list[dict]) -> list[str]:
    """The tab-separated cargo arguments that name each package's targets
    `--all-targets` may leave out, for its default and for all features."""
    lines = []
    for package in packages:
        default, every = [], []
        for target in package["targets"]:
            if "bench" in target["kind"]:
                args = ["--bench", target["name"]]
            elif "test" in target["kind"] and not target["test"]:
                args = ["--test", target["name"]]
            else:
                continue
            every += args
            if not target.get("required-features"):
                default += args
        # The name alone is ambiguous when the dependencies hold another
        # version of the crate.
        crate = ["-p", f"{package['name']}@{package['version']}"]
        if default:
            lines.append("\t".join(crate + default))
        if every:
            lines.append("\t".join([*crate, "--all-features", *every]))
    return lines


def main(argv: list[str]) -> int:
    if argv not in (
        ["has-target", "lib"],
        ["has-target", "doc"],
        ["direct-deps"],
        ["direct-versions"],
        ["published-libs"],
        ["named-targets"],
    ):
        print(USAGE, file=sys.stderr)
        return EXIT_USAGE
    try:
        metadata = json.loads(sys.stdin.buffer.read())
        packages = metadata["packages"]
        if argv[0] == "has-target":
            lines = ["yes"] if has_target(packages, KINDS[argv[1]]) else []
        elif argv[0] == "direct-deps":
            lines = direct_deps(packages)
        elif argv[0] == "direct-versions":
            lines = direct_versions(metadata)
        elif argv[0] == "published-libs":
            lines = published_libs(packages)
        else:
            lines = named_targets(packages)
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        print(
            f"cargo-metadata: the input is not cargo's metadata ({error!r})",
            file=sys.stderr,
        )
        return EXIT_USAGE
    sys.stdout.write("".join(f"{line}\n" for line in lines))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
