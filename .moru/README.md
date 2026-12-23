# .moru

The moru common rules (`rules/`), the shared tooling (`scripts/`: checks,
git hooks, recipes) and the templates of what a sync writes outside this
directory (`templates/`).

In the moru repository this directory is the source and is edited here. In
every other repository it is a copy of the moru release that `moru.conf`
pins and `MANIFEST` names, written by `just sync-moru`: each file the same
bytes as moru's, all but the scripts of another kind. There it is never
edited, holds nothing else, and `just verify` fails if a copy differs
(`.moru/rules/README.md#source-of-truth`).
