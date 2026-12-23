# shellcheck shell=bash disable=SC2034  # the patterns are read by check-private.sh, which sources this file
# The built-in patterns of check-private.sh (.moru/scripts/check-private.sh,
# header), and the reader of the machine's private terms.
#
# Their limits. An address with an encoded @ in its local part before an
# allowed domain (`bob%40corp.io@example.com`) passes as the allowed one:
# only a deliberate one is written so, and review catches that. The
# home-path and e-mail patterns read non-ASCII letters as UTF-8 only: in a
# file in another encoding (EUC-KR, CP949, Latin-1), a home path whose user
# name starts with one, and an address with one right before or after its @,
# pass. The home-path patterns refuse every `/home/<name>/` and
# `/Users/<name>/` segment, inside a URL or a relative path too (a docs.rs
# link to a crate named `home`): kept strict by the maintainer's decision, so
# such text is reworded. Long random text (base64 data) can match a token
# pattern by chance.

# A pattern must not match its own text here: these files are scanned too.
# Token formats are case-sensitive, so ordinary words do not match them.
token_patterns=(
  # `( BLOCK)?`: an armored PGP secret key.
  '-----BEGIN ([A-Z0-9]+ )*PRIVATE KEY( BLOCK)?-----'
  'gh[pousr]_[A-Za-z0-9]{36}'
  'github_pat_[A-Za-z0-9_]{40,}'
  '(AKIA|ASIA)[0-9A-Z]{16}'
  'AIza[0-9A-Za-z_-]{35}'
  'xox[abprs]-[A-Za-z0-9-]{10,}'
  '(^|[^A-Za-z0-9_-])sk-(ant-)?[A-Za-z0-9_-]{20,}'
  '(^|[^A-Za-z0-9])cio[A-Za-z0-9]{30,}'
  # Stripe, GitLab, npm, PyPI, Slack (app token, webhook), SendGrid, Hugging
  # Face, DigitalOcean.
  '[rs]k_live_[A-Za-z0-9]{16,}'
  'glpat-[A-Za-z0-9_-]{20}'
  'npm_[A-Za-z0-9]{36}'
  'pypi-AgE[A-Za-z0-9_-]{20,}'
  'xapp-[0-9]-[A-Za-z0-9-]{10,}'
  'hooks\.slack\.com/services/T[A-Z0-9]+/B[A-Z0-9]+/[A-Za-z0-9]+'
  'SG\.[A-Za-z0-9_-]{22}\.[A-Za-z0-9_-]{43}'
  'hf_[A-Za-z0-9]{34}'
  'dop_v1_[0-9a-f]{64}'
  # A Korean resident or alien registration number: YYMMDD, a hyphen or en
  # dash, then seven digits starting with 1-8; not inside a longer number or
  # a hex hash. The separator is required: without it, 13-digit millisecond
  # timestamps match, and a space joins unrelated numbers in data.
  '(^|[^[:alnum:]])[0-9]{2}(0[1-9]|1[0-2])(0[1-9]|[12][0-9]|3[01])(-|–)[1-8][0-9]{6}($|[^[:alnum:]])'
)
# How a user name in a home path starts: a letter of any script or `_`, after
# digits too (digits alone are an id in a web route), or such a letter
# URL-encoded (the first byte of a UTF-8 character) or JSON-escaped (not ASCII
# or U+2000-2FFF); not a placeholder (`<user>`, `$USER`) or a hidden directory.
user='([0-9]{0,32}[[:alpha:]_]|%[C-F][0-9A-F]|\\u(00[89A-Fa-f]|0[1-9A-Fa-f][0-9A-Fa-f]|[13-9A-Fa-f][0-9A-Fa-f]{2})[0-9A-Fa-f])'
# Case-sensitive too, but matched per character, for names in any script.
name_patterns=(
  # A home path anywhere, as written (`api.github.com/users/x/` is a URL).
  "/(home|Users)/${user}[[:alnum:]._%\\-]*/"
  # A macOS home at a word start; lowercase `/users/` is a web route.
  "(^|[^[:alnum:]._~-])/Users/$user"
)
# Matched in any case (Windows paths and host names are case-insensitive),
# as are the private terms: a Linux home at a word start; a Windows home
# (`C:`, or WSL's `/mnt/c`); a home written with backslashes (Windows, WSL's
# `\\wsl$\<distro>\home\<user>`, escaped); a JSON-escaped or URL-encoded
# home; a session link, plain, JSON-escaped or URL-encoded.
path_patterns=(
  "(^|[^[:alnum:]._~-])/home/$user"
  "([A-Za-z]:|/mnt/[a-z])/Users/$user"
  "\\\\+(home|Users)\\\\+$user"
  "\\\\/(home|Users)\\\\/$user"
  "%2F(home|Users)%2F$user"
  'claude\.ai/code/session_'
  'claude\.ai\\/code\\/session_'
  'claude\.ai%2Fcode%2Fsession_'
)
# Matched with `grep -P`: the extended-regex engine is quadratic on a long
# line (minified or data files) and would stall a commit.
# The @ may be URL-encoded (a link that carries an address) or JSON-escaped.
# Read byte by byte; $letter is a non-ASCII letter's UTF-8 bytes, leaving out
# the punctuation and symbols of U+0080-00BF, U+2000-303F and U+F000 on (and
# with them the rare letters above U+FFFF). One
# before the @ is enough of a local part, and text in another script right
# after an ASCII address (`.com` and a Korean particle) is not part of it.
# The ASCII local part is bounded at RFC 5321's 64 octets (§4.5.3.1.1): an
# unbounded one backtracks over a long run of its characters (hex or base64
# data) until PCRE's backtracking limit stops the scan; a longer one is still
# found, by its last 64 characters, unless those hold `%40` and an allowed
# domain right before the real @, which only an address
# written to pass is.
letter='(?:[\xc3-\xdf][\x80-\xbf]|[\xe0\xe1\xe4-\xed][\x80-\xbf]{2}|\xe3[\x81-\xbf][\x80-\xbf])'
ascii='[A-Za-z0-9.-]'
email_re="(?:[A-Za-z0-9._%+-]{1,64}|$letter)(?:@|%40|\\\\u0040)(?:$ascii+\\.[A-Za-z]{2,}|$ascii*$letter(?:$ascii|$letter)*\\.(?:[A-Za-z]{2,}|$letter+)|$ascii+\\.$letter+)"
# Addresses that are meant to be public, reserved names (RFC 2606) and an
# image's scale suffix (`icon@2x.png`).
email_allow='(@users\.noreply\.github\.com|^noreply@(github|anthropic)\.com|@([^@]+\.)?example\.(com|org|net)|\.(test|example|invalid|localhost)|^git@github\.com|@[1-9]x\.(png|jpe?g|gif|webp|svg|avif))$'

# read_private_terms <file>: the terms of private-terms.txt into the array
# `private_terms`; a file that cannot be read, a term with a comment after
# it or an invalid regex stops the check (exit 2).
read_private_terms() {
  local t
  if [[ ! -f "$1" || ! -r "$1" ]]; then
    echo "check-private: cannot read $1 as a file; fix it." >&2
    exit 2
  fi
  # A UTF-8 byte-order mark, a CR (edited from Windows) or a space left at
  # either end would become part of the regex, which then never matches
  # (a space a term needs is written `[ ]`). Real bytes ($'…'): GNU sed under
  # POSIXLY_CORRECT reads \x in a script literally.
  mapfile -t private_terms < <(sed -E $'1s/^\xef\xbb\xbf//; s/^[[:space:]]+//; s/[[:space:]]+$//' "$1" \
    | grep -vE '^(#|$)')
  for t in "${private_terms[@]}"; do
    # A `# reason` after a term (as moru.conf allows) would become part of
    # the regex, which then never matches.
    if [[ "$t" =~ [[:space:]]# ]]; then
      echo "check-private: the term '$t' in $1 holds ' #': a comment takes a line of its own; a literal '#' after a space is written '[ ]#'" >&2
      exit 2
    fi
    # Matched per character, as the scan matches it.
    LC_ALL=C.UTF-8 grep -qE -e "$t" </dev/null
    if (($? == 2)); then
      echo "check-private: invalid extended regex '$t' in $1" >&2
      exit 2
    fi
  done
}
