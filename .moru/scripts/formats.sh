#!/usr/bin/env bash
# Formatters and linters of every file; Rust is linted with clippy by
# .moru/scripts/lint.sh (.moru/rules/rust.md#code).
#
#   .moru/scripts/formats.sh check   fail on a file that is not formatted (just verify)
#   .moru/scripts/formats.sh write   format the files in place (just fmt)
#   .moru/scripts/formats.sh lint    run the linters (just lint)
#   .moru/scripts/formats.sh file <path>
#                                    format one file as `write` does (the
#                                    Claude Code hook after an edit:
#                                    claude-hook.py); nothing for a file
#                                    the listing below leaves out
#
# Files: tracked and untracked ones, not ignored ones, and not those whose
# `text` attribute is unset (`-text` in a committed .gitattributes: bytes
# kept exactly; `.git/info/attributes` and the user's attributes file are
# not read, since a clone has neither).
#   shell (*.sh, *.bash, *.ksh, or   shfmt, flags below; shellcheck
#   a shebang that runs a shell)
#   Rust (*.rs)                      rustfmt, with the root rustfmt.toml
#                                    (its edition), when there is one (a
#                                    Rust repository); every file, also
#                                    one no crate's module tree reaches
#   Python (*.py, *.pyi, or a        ruff, pinned below, run by uvx:
#   shebang that runs python or
#   `uv run --script`)
#                                    formatted with ruff's defaults,
#                                    linted with the ruff settings
#                                    nearest each file
#   every text file                  no trailing whitespace; ends in a newline
#   Markdown and llms.txt            prose lines of at most 80 characters,
#                                    by rumdl, pinned below, run by uvx,
#                                    with rumdl.toml beside this script
#                                    (.moru/rules/style.md#formats); no
#                                    markdownlint, rumdl or
#                                    prettier-ignore comments
# `write` fixes all of these but the line width and those comments, which
# need rewording, and leaves a file with CRLF line endings (often reference
# data whose bytes must stay exact) untouched, to be marked `-text` or
# converted by hand; so is a file with one stray CRLF line. Its other
# findings show once the CRLF is gone. Shell, Rust and Python files are
# still formatted by shfmt (which writes LF), rustfmt and ruff.
# Stripping trailing whitespace also changes a multi-line string literal
# or a Markdown hard break that ends in spaces; mark such a file `-text`.
# shfmt reads an unquoted array subscript as arithmetic and spaces it:
# `${a[x-y]}` becomes `${a[x - y]}`, another key; quote such keys
# (`${a["x-y"]}`).
# File names with a newline are not supported.
# A file's language is told by name or by its first line (the patterns below),
# Markdown by name only: Markdown not named `*.md` is not checked. A file
# grep reads as binary (a NUL byte in its start)
# is data: no whitespace check. Every file goes to each tool in one
# argument list, so tens of thousands of files stop at the system's limit,
# with an error. A `.rs` file that is not a module (an `include!`d
# expression, a trybuild fixture) fails rustfmt: exempt it with `-text`.
# rustfmt also reads the out-of-line modules of each file it is given, a
# `-text` one among them, and in `write` rewrites them too, unless the
# parent's `mod` item carries `#[rustfmt::skip]` (Verified: rustfmt
# 1.11.0, 2026-12-18: the module is left as it is), which a `-text` module
# needs. An .editorconfig that git ignores, marks
# `-text` or holds above the repository is not read for the `ignore` key,
# though shfmt obeys it. Such a comment shown in a fence or code span, which
# rumdl ignores, and a line that starts with `markdownlint-`, `rumdl-` or
# `prettier-ignore` are refused too (directives(), below):
# reword or rewrap the line.
set -uo pipefail
# SHELLCHECK_OPTS could turn checks off; a GIT_*_PATHSPECS variable would
# change how the one path of `file` is read.
unset CDPATH SHELLCHECK_OPTS GIT_LITERAL_PATHSPECS GIT_GLOB_PATHSPECS GIT_NOGLOB_PATHSPECS GIT_ICASE_PATHSPECS
# grep's [[:space:]] matches Unicode spaces too, under a UTF-8 locale.
export LC_ALL=C.UTF-8
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

# Google's Shell Style Guide
# (https://google.github.io/styleguide/shellguide.html): 2 spaces, no
# tabs (5.1, -i 2); case alternatives indented (5.5, -ci); a pipeline or
# && / || chain split over lines starts each line with its operator (5.3,
# -bn). Its 80-column limit is not checked: shfmt has no line length.
shfmt_flags=(-i 2 -ci -bn)
ruff=ruff@0.17.6
rumdl=rumdl@0.4.2
# Line numbers named in one trailing-whitespace message.
max_listed=5

mode="${1:-}"
only=()
case "$#:$mode" in
  1:check | 1:write | 1:lint) ;;
  2:file)
    [[ -f "$2" ]] || {
      echo "formats: file: '$2' is no file; name one of the repository's files" >&2
      exit 2
    }
    only=(-- ":(literal)$(realpath -m -- "$2")")
    ;;
  *)
    echo "usage: $0 check|write|lint|file <path>" >&2
    exit 2
    ;;
esac
root="$(git rev-parse --show-toplevel)" || exit 2
cd "$root" || exit 2
need=(shfmt)
[[ "$mode" == lint ]] && need+=(shellcheck)
for cmd in "${need[@]}"; do
  command -v "$cmd" >/dev/null || {
    echo "formats: $cmd not found; install it (a machine prerequisite: .moru/rules/dependencies.md#development-tools)" >&2
    exit 2
  }
done
listing="$(mktemp)" || exit 2
# An empty git directory, for reading the attributes of the committed
# .gitattributes files alone (below).
attr_git="$(mktemp -d)" || exit 2
trap 'rm -f "$listing"; rm -rf "$attr_git"' EXIT

fail() {
  echo "formats: $1" >&2
  status=1 problems=$((problems + 1))
}
status=0 problems=0

crlf() { # <file>: fails (and reports) when the file has CRLF line endings
  grep -aq -e $'\r$' -- "$1" || return 1
  fail "$1: CRLF line endings; if its bytes must stay exact (reference data), mark it -text in a .gitattributes (.moru/rules/code.md), otherwise convert it to LF"
}

# All candidate files with their `text` and `moru-width` attributes
# (NUL-separated: path, attribute, value, one triple per attribute in that
# order), then the text ones among them. Here `-moru-width` and
# `moru-width=own` in a .gitattributes both turn off only the line-width
# check (.moru/rules/style.md#formats: what else the first turns off, and
# where the second is allowed). The attributes are those of the repository's
# own .gitattributes files in the working tree (one git ignores counts too,
# which only a deliberate setup holds): git is pointed at an empty git
# directory, so it reads no `.git/info/attributes`, and told to read no
# system or user attributes file either.
# A hook's location variables would name the repository's own index and
# git directory.
own_git=(env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_COMMON_DIR -u GIT_OBJECT_DIRECTORY)
attributes() { # <attribute>...: git check-attr -z --stdin, as above
  GIT_ATTR_NOSYSTEM=1 "${own_git[@]}" git --git-dir="$attr_git" --work-tree="$root" \
    -c core.attributesFile=/dev/null check-attr -z --stdin "$@"
}
"${own_git[@]}" git init -q --bare --template= "$attr_git" || exit 2
if ! git ls-files -z --cached --others --exclude-standard "${only[@]}" | attributes text moru-width >"$listing"; then
  echo "formats: cannot list the repository's files with git" >&2
  exit 2
fi
text=()
declare -A no_width=()
while IFS= read -r -d '' f && IFS= read -r -d '' _ && IFS= read -r -d '' value \
  && IFS= read -r -d '' _ && IFS= read -r -d '' _ && IFS= read -r -d '' width; do
  [[ "$width" == unset || "$width" == own ]] && no_width[$f]=1
  [[ "$value" != unset && -f "$f" && ! -L "$f" ]] && grep -Iq -e . -- "$f" && text+=("$f")
done <"$listing"

# shfmt -f leaves out a file that an `ignore = true` section of a
# .editorconfig matches, and has no setting to stop it, so that key is
# refused: a tool's own exclude setting exempts no file
# (.moru/rules/code.md); `-text` keeps a file's bytes.
for f in "${text[@]}"; do
  [[ "$f" == .editorconfig || "$f" == */.editorconfig ]] || continue
  lines="$(grep -aniE -e '^[[:space:]]*ignore[[:space:]]*[=:][[:space:]]*true' -- "$f" | cut -d: -f1 | paste -sd, -)"
  [[ -z "$lines" ]] \
    || fail "$f: line $lines: an \`ignore\` key, which takes files out of shfmt and shellcheck; remove it, or mark the files -text in a .gitattributes (.moru/rules/code.md)"
done

shell=() rust=() python=() prose=()
if ((${#text[@]})); then
  shell_list="$(shfmt -f -- "${text[@]}")" || {
    echo "formats: shfmt could not list the shell files (above)" >&2
    exit 2
  }
  [[ -z "$shell_list" ]] || mapfile -t shell <<<"$shell_list"
fi
# The shebangs of shell scripts: shfmt -f leaves out some (`env -S bash -eu`,
# dash, ksh) and every hidden file, so each file is also looked at here; and
# those that run Python: python, python3 or python3.15 as a word (`env
# python3`, `uv run … python -S`), or `uv run --script` (PEP 723).
shell_shebang='^#![[:space:]]*[^[:space:]]*/(env[[:space:]]+((-[^[:space:]]*|[A-Za-z_]+=[^[:space:]]*)[[:space:]]+)*(-S)?([^[:space:]]*/)?|busybox[[:space:]]+)?(bash|sh|dash|ksh|mksh)([[:space:]]|$)'
# The same pattern as moru_references.PYTHON_SHEBANG, which reads it for
# check-refs.
python_shebang='^#!.*([/[:space:]]python[0-9.]*([[:space:]]|$)|[[:space:]]uv[[:space:]]+run[[:space:]].*--script([[:space:]]|$))'
declare -A is_shell=()
for f in "${shell[@]}"; do is_shell[$f]=1; done
for f in "${text[@]}"; do
  case "$f" in
    *.sh | *.bash | *.ksh) [[ -n "${is_shell[$f]:-}" ]] || shell+=("$f") ;;
    *.py | *.pyi) python+=("$f") ;;
    *.rs) [[ ! -f rustfmt.toml ]] || rust+=("$f") ;;
    *.md | llms.txt | */llms.txt) [[ -n "${no_width[$f]:-}" ]] || prose+=("$f") ;;
    *)
      [[ -z "${is_shell[$f]:-}" ]] || continue
      first=''
      IFS= read -r first <"$f" || true
      if [[ "$first" =~ $python_shebang ]]; then
        python+=("$f")
      elif [[ "$first" =~ $shell_shebang ]]; then
        shell+=("$f")
      fi
      ;;
  esac
done

# ruff is given the file names listed above, never a directory to walk: in
# a repository that holds secrets, the files marked -text are left out
# (.moru/rules/security.md), and a walk would read them. A ruff `exclude`
# in the repository applies only to a walk, and --no-force-exclude keeps a
# `force-exclude = true` from applying it to named files too, so it exempts
# no file here: that would be a skip outside moru.conf; `-text` keeps a
# file's bytes.
ruff_run() { # <ruff command> <arguments>...
  command -v uvx >/dev/null || {
    fail "uvx (from uv, a machine prerequisite) is needed for the Python files"
    return
  }
  # For `check`, ruff's own --quiet drops only its success line ("All
  # checks passed!"); its findings stay. `format` keeps its output: there
  # --quiet would also drop the error naming a file it cannot parse.
  local options=() tool=("$ruff")
  case "$1" in
    # The user's own ruff settings (~/.config/ruff) would decide where the
    # repository has none; uvx itself still reads the user's uv settings.
    check) options=(--quiet) tool=(--from "$ruff" env XDG_CONFIG_HOME=/nonexistent ruff) ;;
    # One format for every repository's Python, ruff's defaults
    # (.moru/rules/python.md#toolchain): --isolated reads no settings file,
    # so a repository's own line length or quote style does not apply;
    # --no-cache: such a run keeps no cache.
    format) options=(--isolated --no-cache) ;;
  esac
  uvx --quiet "${tool[@]}" "$1" --no-force-exclude "${options[@]}" "${@:2}" || fail "ruff $1 failed (above)"
}

# rumdl is given the Markdown files listed above, as ruff is its files, and
# this script's rumdl.toml by path, so a repository's own configuration
# exempts nothing; --no-cache keeps it from writing .rumdl_cache/, and
# --deny-config-warnings makes a setting it does not know an error, not a
# silent default.
rumdl_run() {
  command -v uvx >/dev/null || {
    fail "uvx (from uv, a machine prerequisite) is needed for the Markdown files"
    return
  }
  uvx --quiet "$rumdl" check --quiet --config "$here/rumdl.toml" --no-cache --deny-config-warnings --output-format concise -- "${prose[@]}" \
    || fail "rumdl found prose lines over 80 characters (above), or failed; wrap the prose (.moru/rules/style.md#formats)"
}

# rumdl obeys markdownlint's and its own comments that turn rules off
# (`<!-- markdownlint-disable -->`, `<!-- rumdl-disable-file -->`), and has
# no setting to ignore them, so they are refused: only moru-width exempts
# a file. It also leaves out the line after `<!-- prettier-ignore -->`
# (Verified: rumdl 0.4.2, 2026-12-20). rumdl reads them case-sensitively, at the start of a comment,
# which may begin lines before (what else the pattern refuses: the
# header).
directives() { # <file>
  local lines
  lines="$(grep -anE -e '(<!--|^)[[:space:]]*((markdownlint|rumdl)-|prettier-ignore)' -- "$1" | cut -d: -f1 | paste -sd, -)"
  [[ -z "$lines" ]] \
    || fail "$1: line $lines: a markdownlint, rumdl or prettier-ignore comment, which can turn the width check off; remove it (only the moru-width attribute exempts a file: .moru/rules/style.md#formats)"
}

# rustfmt is given every Rust file, not only those `cargo fmt` reaches from
# the crate roots: a file no module tree includes (a fixture, an
# `include!`d one) is formatted too, with the root rustfmt.toml (its
# edition and options) by path: rustfmt would otherwise take the
# rustfmt.toml or .rustfmt.toml nearest each file, which could turn
# formatting off.
rustfmt_run() { # <rustfmt arguments>...
  command -v rustfmt >/dev/null || {
    fail "rustfmt (a toolchain component: rustup component add rustfmt) is needed for the Rust files"
    return
  }
  rustfmt --config-path rustfmt.toml "$@" -- "${rust[@]}" || fail "rustfmt failed (above)"
}

case "$mode" in
  lint)
    if ((${#shell[@]})); then
      # --norc: a repository's .shellcheckrc could turn checks off for every
      # script; one line is silenced with `# shellcheck disable=`, in review,
      # and a script names what it needs (`source-path=`, `enable=`) in its
      # own `# shellcheck` directives.
      shellcheck --norc -x -P SCRIPTDIR -- "${shell[@]}" || fail "shellcheck found problems (above)"
    fi
    ((${#python[@]})) && ruff_run check -- "${python[@]}"
    ;;
  check)
    if ((${#shell[@]})); then
      shfmt -d "${shfmt_flags[@]}" -- "${shell[@]}" || fail "shell files not formatted (diff above); run 'just fmt'"
    fi
    ((${#rust[@]})) && rustfmt_run --check
    ((${#python[@]})) && ruff_run format --check --diff -- "${python[@]}"
    for f in "${text[@]}"; do
      crlf "$f" && continue
      lines="$(grep -anE -e '[[:space:]]$' -- "$f" | cut -d: -f1)"
      if [[ -n "$lines" ]]; then
        count="$(wc -l <<<"$lines")"
        shown="$(head -n "$max_listed" <<<"$lines" | paste -sd, -)"
        ((count > max_listed)) && shown+=",… ($count lines)"
        fail "$f: trailing whitespace on line $shown; run 'just fmt'"
      fi
      [[ "$(tail -c1 -- "$f")" == "" ]] || fail "$f: no newline at the end; run 'just fmt'"
    done
    for f in "${prose[@]}"; do directives "$f"; done
    ((${#prose[@]})) && rumdl_run
    ;;
  write | file)
    ((${#shell[@]})) && { shfmt -w "${shfmt_flags[@]}" -- "${shell[@]}" || fail "shfmt failed (above)"; }
    ((${#rust[@]})) && rustfmt_run
    ((${#python[@]})) && ruff_run format -- "${python[@]}"
    for f in "${text[@]}"; do
      crlf "$f" && continue
      if grep -aqE -e '[[:space:]]$' -- "$f"; then
        sed -i -E 's/[[:space:]]+$//' -- "$f" || fail "$f: cannot remove trailing whitespace"
      fi
      [[ "$(tail -c1 -- "$f")" == "" ]] || echo >>"$f" || fail "$f: cannot add the final newline"
    done
    ;;
esac
# Last, so a tool's own closing line is not read as the result.
if ((status)); then echo "formats: $mode: $problems problem(s) (above)" >&2; else echo "formats: $mode: ok"; fi
exit "$status"
