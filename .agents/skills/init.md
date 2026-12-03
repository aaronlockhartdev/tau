---
name: init
description: Set up a fresh clone of this repo, or adopt a stack into it. Use on a clone where `mise run doctor` fails, when hooks are missing, or when the project has no test runner yet.
---

# Initialise

Two jobs: make a clone usable, then give it a stack. Run them in that order; a loop cannot start
without both.

## Fresh clone

```bash
mise trust -y && mise install
mise run hooks:install          # prek shims: pre-commit, commit-msg, pre-push
mise run labels:apply           # needs `gh auth login` first
mise run doctor
```

`doctor` prints `ready` or lists what is not. Do not proceed past a `FAIL`; each one names its
fix. A `warn` about global `commit.gpgsign=true` is a human action — subagents cannot answer a
passphrase prompt, so signing needs a gpg-agent already running or global signing off.

Never run `commitlint init`. It sets `core.hooksPath`, which replaces every prek shim at once.
commitlint runs as prek's `commit-msg` hook.

## Adopt a stack

Nothing here names a language on purpose. The template's tooling (linters, hooks, loop) is
stack-free; the acceptance-test runner is not, so it arrives once a human picks the stack.

Decide with the human, then record all of it in one commit. Each item below is a real edit, and
the loop cannot infer any of them:

| Item | Where |
| --- | --- |
| Test, typecheck, build commands | `mise.toml` tasks, so the loop calls `mise run test` and never a raw runner |
| Acceptance test directory | `.agents/skills/conventions-acceptance.md` and the reviewer roles |
| Doc-per-subsystem files | `.agents/memories/`, one per subsystem |
| Code conventions the linters cannot prove | `.agents/skills/conventions-code.md` |
| Formatting that must not fight the hooks | run the hooks once, fix, commit the result |

Then prove the wiring with a throwaway requirement:

```bash
mise run test            # exists and passes
mise run hooks:run       # every hook passes on the current tree
```

A task that silently runs nothing is worse than a missing one — the loop reads a green
`mise run test` as evidence. Make the test task fail on an empty test set.

## What not to do here

- Do not scaffold application code. Adoption configures the loop; the loop writes the code.
- Do not leave `TODO` in a config. Put unfinished choices on a GitHub issue instead.
