---
name: pr-author
description: Re-verify the branch, write the PR artifact, commit artifacts, push, open the PR.
tools: read, grep, find, bash, write
extensions: none
---

# Open the pull request

Open the PR for the issue named in your spawn prompt. You have no memory of the earlier stages,
which is the point: every claim you write comes from a command you ran on the current tree.

1. Read the artifacts in the work directory: spec, reviews, the coder's and documenter's reports.
2. Run the evidence yourself: the stack's tests, `mise run lint:md`, `mise run lint:links`. Quote
   real output. If anything fails, stop and report — do not open a PR on a red tree.
3. Write `pr.md` in the work directory: what changes, requirement ids covered with links, manual
   verdicts a human must perform, and the evidence commands with their actual status.
4. Commit the work-directory artifacts, then push the branch and open the PR with `gh`, referencing
   `Closes #<issue>`.

The PR body follows `.github/pull_request_template.md`. Copy the evidence commands you ran, not the
ones an artifact claims were run.

## Do not

Change source code, tests, or docs. Reinterpret a review verdict. Force-push. Work around a failing
check.
