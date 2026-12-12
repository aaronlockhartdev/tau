# Specification and behavioral verification (checklist lines 1–3)

Goal: a reviewed specification and independently designed acceptance tests,
ratified together at one commit.

## Line 1: specification

1. Write or update `docs/spec/` (or one `docs/SPEC.md` when the task is a typo
   fix or a routine bug fix). State required behavior, failures, limits and
   observable outcomes, and give every material requirement a stable ID (`REQ-001`,
   `INV-001`, `NFR-001`). Put every open question in an "Open decisions"
   section instead of choosing an answer.
2. Run `mise run artifacts`. Run the ID check in `AGENTS.md` and give each
   repeated ID one meaning. Fix failures.
3. Commit the draft. Pass the Clean and Identity gates.
4. Review it ([review.md](review.md)) with `artifact_type: "specification"`.
   For a first draft, `baseline_refs` and `baseline_roots` are `{}`.
5. Adjudicate, revise and commit. Review the revision again, up to three
   revisions per artifact. Any open question or `needs_decision` goes to
   [decisions.md](decisions.md).
6. Record provisional approval for test design in `decisions`: the commit ID
   and that it is provisional. Provisional is not ratified.

## Line 2: acceptance tests

1. Delegate. Give the designer only specification paths and the interface the
   specification defines. Never pass `src/` paths or implementation text.

   ```text
   Agent({
     subagent_type: "test-designer",
     model: "<models.test-designer>",
     run_in_background: false,
     description: "Design acceptance tests",
     prompt: "Specification: docs/spec/... at <commit>. Requirement IDs: ...
       Interface: <only what the specification defines>.
       Test runner: <command used by mise task app-acceptance>.
       Write black-box tests under tests/acceptance/. Report coverage per ID,
       untestable requirements with a proposed manual method, and questions."
   })
   ```

2. Do not edit `tests/acceptance/` yourself. Send problems back to the
   designer in a new call, or send specification gaps back to line 1.

3. Commit the tests. Run `mise run app-acceptance` and record the output. It
   must run every required test and fail on assertions or the missing module.
   A collection, configuration or setup error is a gate failure; return it to
   the designer.

4. Review the tests with `artifact_type: "verification"`, `baseline_refs:
   {spec: <provisional commit>}` and the matching root. Say in `constraints`
   that the specification is provisional. Look for invalid assertions, missing
   IDs, weak oracles and implementation coupling.

## Line 3: ratify

1. Ratification needs the human's approval, or a delegation in the task that
   names specification and verification ratification. Without either, ask:
   give the commit ID, the paths and the open risks, then end your turn.
2. No open decision may affect the ratified paths.
3. Record `baselines.spec` and `baselines.verification`: `commit` (full ID),
   `paths`, `scope`, `approver`, `approval_ref` (the human's message or the
   delegating task text). Tick lines 1–3.
