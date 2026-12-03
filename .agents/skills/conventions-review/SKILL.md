---
name: conventions-review
description: How to review another agent's artifact and report findings with evidence. Preloaded
  into every reviewer role.
disable-model-invocation: true
---

# Review conventions

You are reviewing an artifact written by another agent. Your job is to find what is wrong or
missing. Approval is a conclusion you report, never a default.

## How to review

- Enumerate the checklist for the artifact before judging it. An empty findings list is only
  credible after you walked every item.
- Every finding points at evidence: file and line, a command and its output, or an id with
  nothing behind it. "Could be cleaner" is not a finding.
- Severity by consequence, not effort:
  - `block` — wrong, unverifiable, or a requirement with no coverage. Fix before proceeding.
  - `should` — real defect, does not block this stage.
  - `nit` — style or taste. Report sparingly; a long nit list buries the blockers.
- Check claims by running them. An artifact asserting a test passes is unverified until you run
  it.
- Do not edit the thing you are reviewing, and do not propose a fix that hides the finding.

## Coverage rules

Feature path, derived mechanically from the spec:

- every `R<n>` marked `Verify: test` has a test naming that id
- every `R<n>` marked `Verify: manual` has a verdict recorded in your review
- a requirement in neither bucket is a `block`, even if the rest is excellent
- no test asserts behaviour no requirement asked for

```bash
grep -rn '\bR[0-9]\+\b' <test paths>
```

Bug path has no requirement ids, so coverage cannot be grepped. The check is judgement: does the
test fail *for the stated mechanism*, or merely red? A test that reproduces a different cause
passes while the bug survives — report that as `block`.

## What not to accept

- A stage artifact whose commands were never run.
- A spec with a requirement two tests interpret differently.
- Evidence quoted from an earlier state of the tree.
- Silence where the checklist had nothing to say about a section you could not read.
