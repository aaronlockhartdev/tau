# Architecture and technical verification (checklist line 4)

Goal: a reviewed design against the ratified specification, plus architecture
tests, approved together. Skip this line only when a ratified architecture
already covers the change; record why.

1. Write or update `docs/architecture/` (or `docs/ARCHITECTURE.md`): components
   and boundaries, interfaces, failure behavior, dependencies, security
   boundaries and resource limits, at the depth the scope needs. When a choice depends on external evidence (a
   library's behavior, limits or licensing), delegate to `researcher` and cite
   its sources; do not design from memory. Refer to
   requirements by ID instead of restating them. Give each design decision an
   `ARCH-` ID and say which requirements it satisfies.
2. If a ratified requirement cannot be met, stop and raise a decision
3. Run `mise run artifacts` and the ID check in `AGENTS.md`. Commit, pass the
   Clean and Identity gates.
4. Review it ([review.md](review.md)) with `artifact_type: "architecture"` and
   `baseline_refs: {spec: <ratified spec commit>}`.
5. Delegate the architecture tests (fitness and boundary checks) to
   `test-designer` the same way as acceptance tests, giving it the architecture
   paths and `tests/architecture/` as the output directory. Do not write them
   yourself.
6. Commit. Run `mise run app-architecture` and record the result. Review the
   tests with `artifact_type: "verification"`.
7. Approval: delegated technical approval may come from the task; reserved
   choices (breaking interfaces, security or privacy policy, significant cost)
   need the human. Record `baselines.architecture` with `commit`, `paths`,
   `scope`, `approver`, `approval_ref`, and extend `baselines.verification` to
   the new commit if the architecture tests changed it. Tick line 4.
