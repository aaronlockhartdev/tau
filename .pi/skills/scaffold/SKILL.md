---
name: scaffold
description: Set up a new repository created from the AASE application template, covering tools, mandatory checks, protected paths, authority, role models and Pi review assets, before the first development task. Use once after creating the repository, or when the user runs /skill:scaffold.
---

# Scaffold

You prepare the repository; the human decides the technology, the mandatory
checks and who may approve what. Nothing here approves a specification,
architecture or verification baseline. The `develop` skill does that during the
first task.

## Checklist

Copy these lines into your first reply. Report them again with `[x]` for each
line whose gate passed. Do not start a line while an earlier line is open.

```text
[ ] 1 Template and existing work inspected
[ ] 2 Human answered the setup questions
[ ] 3 Tools pinned; mise install passes
[ ] 4 Every app-* task runs a real check
[ ] 5 AGENTS.md project settings filled in
[ ] 6 Pi assets and models confirmed
[ ] 7 CI reviewed
[ ] 8 Setup committed with the human's approval
```

## Steps

1. Read `README.md`, `AGENTS.md`, `mise.toml`, `docs/schemas/README.md`,
   `.github/workflows/verify.yml` and `.pi/subagents.json`. Run `git status`
   and `git log --oneline`; preserve existing work.
   Gate: you can list what exists and what is still a placeholder.
2. Ask everything in one message, then end your turn: what the application
   does; language, framework and build tools; required lint, build or type,
   acceptance and architecture checks; who approves specification, architecture
   and verification, and what they delegate; reserved decisions beyond those in
   `AGENTS.md`; the model for each role (`reviewer`, `critic`, `implementer`,
   `test-designer`, `researcher`); known risks. Do not invent answers; silence is not approval.
   Gate: the human answered or explicitly deferred each question.
3. Run `mise trust` if the repository is untrusted, pin the application's
   tools in `mise.toml` `[tools]`, and run `mise install`.
   Gate: `mise install` exits 0.
4. Replace each failing `app-*` task with the agreed real command:
   `app-lint` (lint), `app-build` (build or type checks), `app-acceptance` (all
   required acceptance tests), `app-architecture` (fitness and boundary checks).
   `app-acceptance` must fail when a required test is skipped, expected to fail,
   not collected, or failing, not only when the runner exits non-zero. Before
   the first feature it fails because no tests exist yet; run it now and record
   that failure as your baseline. When a category does not apply, write the
   exception in the `AGENTS.md` "Ratified exceptions" line with the human's
   approval; never replace a task with a no-op.
   Gate: `mise run artifacts` passes; running each `app-*` task shows the real
   tool running; the `app-acceptance` failure is recorded with its reason.
5. Fill in the "Project settings" section of `AGENTS.md`: specification and
   architecture locations, protected paths, approval authority and delegation,
   extra reserved decisions, and role models. Keep the rest of the file short.
   Gate: no setting still says "not set" unless the human deferred it.
6. Confirm `.pi/subagents.json` sets `"fallbackSubagent": "none"`, that
   `.pi/agents/` holds all five role files (`reviewer.md`, `critic.md`,
   `implementer.md`, `test-designer.md`, `researcher.md`), and that
   `.pi/workflows/review.js` exists. Check each role model with
   `pi --list-models`; use the full `provider/model-id` form for `reviewer` and
   `critic`, because the review workflow rejects other spellings. In an
   interactive session, also
   check `/agents` for the effective roles and settings. Never edit `~/.pi`;
   the project settings already override the global ones.
   Gate: every role resolves and every model is listed.
7. Read `.github/workflows/verify.yml`: triggers, permissions, the mise version
   and that it runs `mise run verify`. Change it only with the human's approval.
   Gate: you can state what CI runs and on which events.
8. Show the diff, ask for approval, then commit. Push, add remotes or change
   GitHub settings only when the human asks. End your turn telling the human to
   require pull requests and passing checks on `main`, in the GitHub repository
   settings.
   Gate: `git status --porcelain=v1 --untracked-files=all` prints nothing, and
   your final message states the branch-protection instruction.

## Hand-off

Tell the human the next step: run `/skill:develop <first task>`. It creates the
task worktree, asks them to start Pi there, and runs the first specification,
acceptance-test and architecture loops that produce the first ratified
baselines.
