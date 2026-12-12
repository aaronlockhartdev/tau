# Implementation and adversarial verification (checklist lines 5–6)

Goal: a frozen candidate commit, written by `implementer`, that passes
`mise run verify` and survives review.

## Line 5: implement and freeze

1. Precondition: `baselines` holds `spec`, `verification` and `architecture`
   with `approval_ref`. If not, go back; do not start.

2. Delegate:

   ```text
   Agent({
     subagent_type: "implementer",
     model: "<models.implementer>",
     run_in_background: false,
     description: "Implement <task>",
     prompt: "Task: ... Scope: ... Baselines: spec <commit> (docs/spec/...),
       architecture <commit> (docs/architecture/...), verification <commit>.
       Do not change these protected paths: <list from AGENTS.md>.
       Make mise run verify pass. Do not commit. Report changed files,
       commands run with results, and anything you could not satisfy."
   })
   ```

3. Read the report, then run `mise run verify` yourself. A mechanical failure
   (lint, type, build) goes back to the implementer with the output, using
   `resume` on its agent ID; at most three attempts per candidate. Do not fix
   code yourself.

4. If the implementer reports that an acceptance test cannot pass under the
   ratified specification, stop (see Stops in `SKILL.md`). Never edit, skip or
   weaken the test.

5. Run the Protected gate against each ratified commit. When the changed path
   is verification, configuration or CI, stop and ask; the implementer cannot
   revert an authorized change back into existence. When it is a document the
   task never touched, ask the implementer to revert it and re-run the gate.

6. Freeze: stage only the intended files, commit, then pass the Clean and
   Identity gates. Set `candidate_commit` and `stage: "candidate_frozen"`.
   Tick line 5.

## Line 6: review, adjudicate, repair

1. Review ([review.md](review.md)) with `artifact_type: "implementation"`,
   `artifact_paths` = the changed files, and all three baselines.
2. For each confirmed defect, send a repair request to the implementer
   (finding ID, claim, evidence, expected behavior). Repeat line 5 steps 3–6
   for the new commit, then review that commit. At most three repair rounds.
3. If the same trajectory keeps failing, report and ask whether to start one
   replacement candidate from an earlier checkpoint.
4. Tick line 6 only when all of these hold for the current `candidate_commit`:
   - `mise run verify` passed on it and every required acceptance test ran;
   - a counted review covered it, and no blocking finding is unresolved;
   - no protected path changed without approval;
   - every residual risk has a recorded disposition.
