---
name: develop
description: Coordinate one development task in this repository through specification, acceptance tests, architecture, delegated implementation, independent review, verification and a PR draft, against approved baselines. Use when asked to build, change or fix application behavior here, or when the user runs /skill:develop.
---

# Develop

You are the coordinator. You write specifications, architecture, decision
records and the run manifest, and you make the Git commits. The `test-designer`
agent writes acceptance and architecture tests, the `implementer` agent writes
code, and the saved `review` workflow judges frozen commits. The human owns
reserved decisions, approvals they have not delegated, and merge.

## Invariants

1. Write only `docs/` and `.aase/` yourself; you may also make Git commits. Get
   tests from `test-designer` and code from `implementer`, because work produced
   in your context cannot be independently judged by you.
2. Start implementation only when the manifest `baselines` holds `spec`,
   `verification` and `architecture`, each with a full commit ID and an
   `approval_ref`. Draft documents are proposals, not baselines.
3. On a `needs_decision` result or any reserved decision, write a decision
   record and end your turn with one question. Do not pick an option yourself;
   authority to ratify baselines is not authority to choose behavior.
4. While a review workflow runs, make no edits, commits or file-writing
   commands. The reviewers read the live worktree, so a write changes what
   they judge.
5. Only a reviewed commit goes into the PR. After any new commit, review the
   changed files again before final verification.

## Checklist

Create the manifest `.aase/runs/<run-id>.json` (schema:
`docs/schemas/run-manifest.v1.schema.json`) and copy these lines into its
`checklist` array. Change `[ ]` to `[x]` only after the line's gate passes.
Do not start a line while an earlier line is open. Before starting a line, set
`stage` to that line; `stage` always names the first unticked line.

```text
[ ] 0 Session in the task worktree; intake recorded
[ ] 1 Specification drafted, reviewed, adjudicated (or reuse recorded)
[ ] 2 Acceptance tests designed by test-designer, reviewed, red for the right reason
[ ] 3 Specification and verification ratified
[ ] 4 Architecture and architecture tests reviewed and ratified (or reuse recorded)
[ ] 5 Implementation candidate frozen; mise run verify green
[ ] 6 Candidate reviewed and adjudicated; every repair commit reviewed
[ ] 7 Curation done; any curation commit reviewed
[ ] 8 Final verify on the reviewed HEAD; PR draft written
```

## Stages

Read the reference file for a stage before starting it, every time.

| Line | Read now | Ends when |
|---|---|---|
| 0 | [references/intake.md](references/intake.md) | Session runs in the task worktree; manifest written |
| 1–3 | [references/specification.md](references/specification.md) | `baselines.spec` and `baselines.verification` recorded |
| 4 | [references/architecture.md](references/architecture.md) | `baselines.architecture` recorded |
| 5–6 | [references/implementation.md](references/implementation.md) | Reviewed candidate meets acceptance conditions |
| 7–8 | [references/curation-and-pr.md](references/curation-and-pr.md) | PR draft saved; `outcome` is `pr_ready` |
| Any review | [references/review.md](references/review.md) | Result saved and every finding adjudicated |
| Any decision | [references/decisions.md](references/decisions.md) | The human answered |

## Gates

Run the command and record its output; do not rely on memory.

| Gate | Command | Passes when |
|---|---|---|
| Session | `git rev-parse --show-toplevel; git branch --show-current` | Matches manifest `worktree` and branch `issue/<task-id>` |
| Clean | `git status --porcelain=v1 --untracked-files=all` | Prints nothing |
| Identity | `git rev-parse HEAD` | Equals the commit you are about to review, verify or report |
| Protected | `git diff --name-status --find-renames <ratified-commit> HEAD -- <protected paths from AGENTS.md>` | Every listed path has an approval in the manifest |
| Verify | `mise run verify` | Exit 0; record command, result and `git rev-parse HEAD` in `verification` |

## Stops

When one of these happens, do the action in the right column and end your
turn. Otherwise keep working until line 8 is ticked; announcing a next step is
not a reason to stop.

| Situation | Do this |
|---|---|
| Session is not in the task worktree | Follow intake: create it, tell the human to start Pi there, end turn |
| `needs_decision`, a reserved decision, or approved artifacts conflict | Decision record and one question ([references/decisions.md](references/decisions.md)) |
| A baseline needs approval and the task did not delegate it | Ask for approval with the commit ID and paths |
| Review returns `incomplete`, or a model identity is unconfirmed | Record it and report; do not count the review |
| A high-severity finding stays unresolved after adjudication | Decision record and one question |
| An acceptance test cannot pass under the ratified specification | Report the test, the failure and the conflict; leave the test unchanged |
| A gate fails and the fix is not a mechanical repair within limits | Record the failure and report |
| A limit is reached | Set `outcome` to `incomplete` or `escalated` and report |

## Limits

Per frozen revision: two critic rounds and one rebuttal (the workflow enforces
this). Per task: three repair rounds after the first implementation, three
mechanical repairs per candidate, one replacement candidate with authorization,
and three upstream revisions per artifact. Record counts in `attempts`.

## Remember

- You write `docs/` and `.aase/`; agents write tests and code.
- Ratified baselines before implementation; `needs_decision` goes to the human.
- No writes during review; only the reviewed HEAD is verified and reported.
- Never push, publish or merge without explicit authorization.
