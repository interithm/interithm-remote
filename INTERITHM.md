# Interithm Remote Support — fork record

This repository is a modified version of [RustDesk](https://github.com/rustdesk/rustdesk),
© Purslane Ltd. and contributors, licensed under the **GNU AGPL-3.0** (see `LICENCE`).
All Interithm modifications are published here under the same licence.

## Upstream

| Item | Value |
|---|---|
| Upstream repository | https://github.com/rustdesk/rustdesk |
| Base release | **1.5.5** (`c8fcee54fa301850cbe22190e0c2dc38ba4f67bf`) |
| Our working branch | `interithm/main` (based on the upstream tag, not master) |
| Upstream remote name | `upstream` |

## Branches

- `master`: untouched mirror of upstream master (the GitHub fork default). Do not commit here.
- `interithm/main`: upstream release tag + Interithm changes. Releases are built from here.
- `sync/<tag>`: temporary branches for merging a new upstream release.

## Modifications log

Every change to an upstream file must be listed here (AGPL §5a: modified files carry notice).

| Date | Files | Change |
|---|---|---|
| 2026-12-10 | `INTERITHM.md` (new) | This record. |
| 2026-12-10 | `.github/workflows/interithm-windows.yml` (new) | Windows x64 build, generated from upstream `flutter-build.yml` (see header of that file). No upstream files changed. Adds an `unzip` install step (missing on the windows-2022 runner image). |

## Merging an upstream release

```bash
git fetch upstream --tags
git checkout -b sync/<new-tag> interithm/main
git merge <new-tag>              # resolve conflicts, keep Interithm changes
# regenerate .github/workflows/interithm-windows.yml from the new flutter-build.yml
# run the build workflow, then the test checklist in the support-platform docs
git checkout interithm/main && git merge --ff-only sync/<new-tag>
```

Security releases should be merged within one week of publication.
