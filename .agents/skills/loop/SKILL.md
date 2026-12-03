---
name: loop
description: Run the issue-based development loop. Use when starting work from a GitHub issue, resuming interrupted work, or advancing a stage.
---

# Work loop

One issue, one branch, one PR. You orchestrate: each stage is a subagent you spawn with a task, and
you do the human-facing parts. Roles are defined in `.agents/agents/` and start with no context at
all, so every spawn prompt must carry what it needs — issue number, work directory, branch, and the
path of its input artifact.

## Start

```bash
gh issue view <issue> --json number,title,labels
mise run loop:worktree <issue>
cd .worktrees/issue-<issue> && mise trust -y && mise run hooks:install
```

Read the whole issue before the worktree: you need its `kind/*` label to pick the path and its body
to write the spec. A loop starts from an issue that already exists — written by a human, or by you
only when one is explicitly requested. `kind/*` fixes the path and never changes, so it must be on
the issue from the start; if it is missing or the path is unclear, ask before writing a spec.

`.agents/work/<issue>-<slug>/` holds this issue's artifacts. They are tracked, so commit each one.

## Feature path

| Stage | Who | Gate to advance |
| --- | --- | --- |
| `spec` | you and the human | every requirement has `R<n>` and one `Verify:` line |
| `spec-review` | `spec-reviewer` | verdict `pass` |
| `acceptance` | `test-author` | tests exist, red, gap list read |
| `tests-review` | `test-reviewer` | verdict `pass`, coverage derived not claimed |
| `impl` | `coder` | you ran the tests yourself and they are green |
| `docs` | `documenter` | you read the memories diff and ran `mise run lint:md` |
| `review` | `pre-pr-reviewer` | verdict `pass`, every `Verify: manual` has a verdict |
| `pr` | `pr-author` | PR open |

Load `conventions-acceptance` and write the spec yourself with the human, grilling them on anything
ambiguous; do not delegate it — the reviewer exists to catch what the two of you missed. It is the
one conventions file this session reads. Requirements that cannot be tested are `Verify: manual`,
not deleted.

## Bug path

`repro` (`investigator`) → `acceptance` (`test-author`, input `repro.md`) → `tests-review`
(`test-reviewer`) → `impl` (`coder`) → `docs` → `review` → `pr`.

The fix is a different agent from the one that wrote the test, and neither edits the other's work.

## Advancing a stage

```bash
mise run loop:stage <issue> <stage>      # posts the artifact to the issue, moves the label
mise run loop:status <issue>             # where work stands, also how to resume
```

A stage advances only on its gate. A `fail` verdict goes back to the role that produced the
artifact, with the findings named; do not fix a reviewer's findings yourself. Two failures on the
same stage means the input is wrong, not the output — stop and take it to the human.

## Finish

The last commit deletes `.agents/work/`, then `gh pr create`. The PR body comes from `pr.md`.
After merge: `mise run loop:clean <issue>`.

## Rules

- Publish artifacts to the issue as you go. The worktree is disposable; the issue is the record.
- Do not load `conventions-*` files into this session except `conventions-acceptance` for a spec.
- `kind/question` means stop and wait: a human decision is missing.
- Never advance a stage whose artifact you have not read.
