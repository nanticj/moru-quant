#!/usr/bin/env bash
# Formatting in a Rust repository (just fmt, just fmt-check): every file
# with formats.sh, which gives rustfmt every Rust file, the fuzz targets in
# fuzz/ (cargo-fuzz's own workspace) included; rustfmt reads the edition
# and the options from the root rustfmt.toml, given by path.
#
#   .moru/scripts/fmt.sh write [<file>]   format in place: every file, or
#                                         the one file named, as formats.sh
#                                         formats it (`formats.sh file`: a
#                                         -text one is left as it is)
#   .moru/scripts/fmt.sh check            fail on a file not formatted
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
case "${1:-}:$#" in
  write:1 | check:1) ;;
  write:2) exec "$here/formats.sh" file "$2" ;;
  *)
    echo "usage: $0 write [<file>] | check" >&2
    exit 2
    ;;
esac
exec "$here/formats.sh" "$1"
