## What this changes

One or two sentences. Link the issue (`Closes #N`) and the stage artifact that
specified it (the issue comment titled `## Loop stage: spec`).

## Requirements covered

Which requirement IDs from the spec this satisfies. A requirement that is deliberately
not implemented belongs here with the reason — silence about it is indistinguishable
from having lost track of it.

## Tests

- Acceptance tests: paths, and the requirement each pins.
- How the manual-only requirements were verified, if any.
- Coverage check: every requirement in the spec is either covered by a test path or
  listed as manual. A gap here is a defect, not a note.

## Reviewer: things a machine did

State the subagent stages that ran, in order, so the human knows what was and was not
looked at by an independent pass.

- [ ] Spec reviewed adversarially
- [ ] Acceptance tests reviewed for coverage **before** implementation
- [ ] Implementation reviewed

Also confirm the coder did not modify acceptance tests. It is not enforced
mechanically — a subagent with `bash` can edit anything — so this diff is the control.
Look for test files in the diff and ask why.

## Docs

- [ ] `.agents/memories/` updated for every contract this changes
- [ ] No fact duplicated across two docs; links used instead
- [ ] Doc/code inconsistencies listed below rather than resolved silently. The file is
  read as an instruction and the code as tool output, so an agent that finds the two
  disagreeing will follow the file unless it says so out loud.

## Notes for the human

Anything unusual: a shortcut taken with its limit, a decision that should have been
made earlier in the loop, a spec ambiguity resolved by assumption, or documentation
that contradicts the code and which of the two this change followed.
