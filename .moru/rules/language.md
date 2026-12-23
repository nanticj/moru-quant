# Language

- Everything committed is **English**: code, identifiers, comments, docs,
  commit and tag messages, changelogs. Commit and tag messages are UTF-8
  (`i18n.commitEncoding` unset or UTF-8), so they can be checked per
  character. The hooks reject Hangul in commit and tag messages, and a
  message that is not UTF-8 (`.moru/scripts/check-commit-msg.sh`); in
  files, the Korean form of a term is allowed as the next item says, and
  the names in an external API's messages as the item after it says.
- External Korean domain terms (institutions, regulation, financial
  products) are written as the exact Korean term together with its English
  translation — *English (한국어)*, e.g. *business day (영업일)* — on first
  use in a section.
- Code uses only the English form. The one exception is the names an
  external API puts in its messages (field, stream and enum value names,
  e.g. Binance `tickSize`): where code or docs write such a name as the
  API sends or expects it (a string, a serde `rename`, a quoted field),
  it is kept exactly as the API's documentation writes it, never
  translated into the repository's term. Code identifiers follow
  `style.md#formats`. Each such name that maps to a term of the repository
  is listed in `terminology.md` under that term; one with no such term (a
  request id) needs no row.
- Each public repository keeps its canonical mapping in
  `docs/design/terminology.md` (shape: `style.md#document-set`); a
  private one does when it has domain terms of its own. Add a row
  before introducing a new term; one term, one English form for the
  repository's own vocabulary (the names in an external API's messages
  are that API's).
