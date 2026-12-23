"""The `[patch]` tables of a cargo manifest or config, read one way by
check-lock.py, check-paths.py and dev-link.py."""


def patch_paths(document: dict[str, object]) -> list[tuple[str, str, str]]:
    """(source, crate, path) for each crate a `[patch.<source>]` table takes
    from a local `path`, in the document's order. A value that is not a
    table, and an entry without a string `path` (a git or registry patch),
    names no path."""
    found = []
    sources = document.get("patch")
    if not isinstance(sources, dict):
        return found
    for source, crates in sources.items():
        if not isinstance(crates, dict):
            continue
        for crate, entry in crates.items():
            if isinstance(entry, dict) and isinstance(entry.get("path"), str):
                found.append((source, crate, entry["path"]))
    return found
