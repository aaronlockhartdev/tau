# Intake (checklist line 0)

Goal: a Pi session running inside the task worktree, a scope decision, and a
manifest. Review agents read the directory the session runs in, and a workflow
cannot change it, so a session anywhere else reviews the wrong files.

## Steps

1. Read the task, `AGENTS.md`, `docs/spec/`, `docs/architecture/`, and earlier
   manifests in `.aase/runs/` for pending decisions and ratified baselines.
   Read any GitHub issue the human names with `gh issue view`; do not write to
   GitHub.

2. Find the primary checkout and project name:

   ```sh
   primary=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
   project=$(basename "$primary")
   ```

3. Pick a filesystem-safe task ID (issue number or short slug). The task
   worktree is `$primary/../worktrees/$project/<task-id>` on branch
   `issue/<task-id>`.
   - Session already runs there (Session gate passes): continue to step 4.
   - Path exists but is not this repository or not on `issue/<task-id>`
     (check `git -C <path> rev-parse --git-common-dir` and
     `git -C <path> branch --show-current`): stop and report. Do not reuse it.
   - Path does not exist: run
     `git -C "$primary" worktree add "<path>" -b "issue/<task-id>"`, then end
     your turn with: "Start Pi in `<path>` and run `/skill:develop <task>`."

4. Classify the scope and decide which checklist lines run. Record a one-line
   reason for every line you skip.

   | Task | Lines 1–3 | Line 4 | Lines 5–8 |
   |---|---|---|---|
   | Typo or formatting | Reuse | Reuse | Mechanical checks; review optional |
   | Routine bug fix | Reuse if the spec already states the required behavior unambiguously | Reuse if no interface or dependency changes | Full, with a regression test |
   | Small feature | Targeted update | Reuse if no interface or dependency changes | Full |
   | Major feature | Full | Full | Full |
   | Architectural refactor | Reuse if the ratified behavior still holds | Full | Full |
   | Security-critical change | Full; human approves | Full; human approves | Full; stronger or human review |
   | Any other task | Full | Full | Full |

   A project without a ratified architecture runs line 4, because implementation
   review requires an architecture baseline.

5. Read role models from the `AGENTS.md` project settings. If a role has no
   model, ask once. Confirm each is available with `pi --list-models`; reviewer
   and critic need the full `provider/model-id` form.

6. Confirm `.pi/subagents.json` sets `"fallbackSubagent": "none"` and that
   `.pi/agents/` holds all five role files: `reviewer.md`, `critic.md`,
   `implementer.md`, `test-designer.md` and `researcher.md`. Never edit
   `~/.pi`; report a missing project setting.

7. Write `.aase/runs/<run-id>.json`: `run_id`, `task_id`, `worktree`, `scope`,
   `stage: "intake"`, `start_commit` (`git rev-parse HEAD`),
   `candidate_commit: null`, `baselines` (ratified ones from earlier records,
   otherwise `{}`), `attempts: {}`, `decisions: []`, `findings: []`,
   `verification: []`, `outcome: "in_progress"`, `models`, and the
   `checklist` from `SKILL.md`. Run `mise run artifacts` to validate it.
