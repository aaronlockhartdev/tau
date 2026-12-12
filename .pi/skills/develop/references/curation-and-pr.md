# Curation, final verification and PR (checklist lines 7–8)

Goal: keep only durable knowledge, then verify and describe exactly the
reviewed commit.

## Line 7: curation

1. For each confirmed finding and decision, keep what prevents recurrence:
   - an executable regression test (`implementer` writes unit or regression
     tests; `test-designer` writes acceptance or architecture tests);
   - an update to the living specification or architecture, with approval if
     it is a baseline;
   - concise rationale in the living document. Create an ADR under
     `docs/decisions/` when the reason is not visible in the code and a future
     reader who misses it could undo the decision.
2. Find documentation impact: `git diff --name-status --find-renames <start_commit> HEAD`.
   Each living document lists the paths it covers in its `tracks` frontmatter,
   a convention described by `docs/schemas/frontmatter.v1.schema.json` that no
   tool enforces — read the documents and judge coverage yourself. For each
   document whose `tracks` matches a changed path, update it or record a
   reaffirmation with the reason, revision and scope. Do not edit a document
3. Keep raw reports in `.aase/`. Do not copy them into `docs/` or Git.
4. Commit curation changes. Every commit after the last counted review needs a
   review of its changed files ([review.md](review.md), `artifact_type:
   "knowledge"` for documents), except typo or formatting changes; record that
   reason. Tick line 7.

## Line 8: final verification and PR draft

1. Pass the Clean gate. Pass the Identity gate against the last reviewed
   commit; if HEAD differs, go back to line 7 step 4.
2. Run the Protected gate against each ratified commit.
3. Run `mise run verify` and record the command, result and revision.
4. Fill `.github/pull_request_template.md` into `.aase/reports/<run-id>-pr.md`:
   baselines with commit IDs and approvals, the reviewed revision, verification
   results, review models, concise confirmed, rejected and unresolved findings,
   decisions, residual risks and documentation impact.
5. Set `stage` and `outcome` to `pr_ready` and tick line 8.
6. Push or open a draft PR only with explicit authorization. Never merge; the
   human merges after current CI passes on the merge candidate.
