# Running a review

Goal: an independent review and critique of one frozen commit, with every
finding adjudicated against evidence you collected.

## Before launch

1. Pass the Session, Clean and Identity gates. `candidate_commit` is
   `git rev-parse HEAD`; `candidate_root` is `git rev-parse --show-toplevel`.

2. For each baseline commit, make a read-only snapshot and use its absolute
   path as the root. Reuse it if it already exists at that commit. (`$primary`
   and `$project` come from [intake.md](intake.md) step 2.)

   ```sh
   git worktree add --detach "$primary/../worktrees/$project/baseline-<first 12 of commit>" <commit>
   ```

   Confirm each root: `git -C <root> rev-parse HEAD` prints that baseline
   commit and `git -C <root> status --porcelain` prints nothing. A root whose
   HEAD differs reviews the wrong artifact; remove the worktree and re-add it.

3. Use the reviewer and critic models from the manifest `models`.

## Launch

```text
SubagentWorkflow({name: "review", args: {
  task: "<task>", constraints: "<scope, limits, provisional status>",
  artifact_type: "specification|architecture|verification|implementation|knowledge",
  artifact_paths: ["<paths relative to candidate_root>"],
  candidate_commit: "<full ID>", candidate_root: "<absolute path>",
  baseline_refs: {spec: "<full ID>", ...}, baseline_roots: {spec: "<absolute path>", ...},
  reviewer_model: "<provider/model>", critic_model: "<provider/model>",
  max_critique_rounds: 2
}})
```

Then end your turn and wait for the completion notification. Until the result
arrives, do not edit files, commit, or run commands that write; read-only
commands are fine.

## After the result

1. Pass the Clean and Identity gates again. If either fails, the review does not
   count; record why and run it again on a frozen commit.

2. Save the raw result to `.aase/reports/<run-id>-<artifact>-<n>.json`, check it
   with `check-jsonschema --schemafile docs/schemas/workflow-output.v1.schema.json <file>`,
   and add the path to `evidence_paths`.

3. Confirm the model each child actually ran on: the model column in
   `/agents → Workflows`, or the child transcripts when running headless.
   Record them in `models`. A mismatch or unknown model means the review does
   not count.

4. Act on `status`:

   | Status | Action |
   |---|---|
   | `complete` | Adjudicate every finding |
   | `escalated` | Adjudicate; unresolved high-severity findings go to [decisions.md](decisions.md) |
   | `needs_decision` | Adjudicate what you can, then [decisions.md](decisions.md); end turn |
   | `incomplete` | Record `errors`; report; the review does not count |

## Adjudication

For every finding ID, record in the manifest `findings`: `id`, `disposition`
(`confirmed`, `rejected`, `deferred`, `unresolved`), `remediation`
(`not_required`, `pending`, `fixed_unverified`, `verified_closed`), the reason,
and evidence you gathered yourself (command output, file and line). The
critic's assessment is input, not the disposition.

- Rejecting a high-severity finding needs concrete evidence, not the critic's
  verdict. Failure to reproduce alone is not disproof.
- A partially valid finding keeps its ID; correct the claim, then decide.
- Deferring a material risk needs the human's approval.
- A fix closes only after it is verified on a later reviewed commit.
- `complete` means deliberation finished. It is not acceptance.
