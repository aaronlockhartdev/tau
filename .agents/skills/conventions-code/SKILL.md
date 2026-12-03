---
name: conventions-code
description: Rules for implementing a requirement without widening the diff. Preloaded into the
  coder role.
disable-model-invocation: true
---

# Implementation conventions

- Change only what the requirement needs. Unrelated cleanup in the same diff makes the review
  unable to tell which lines answer the requirement.
- Acceptance tests are written by another role. Do not edit them. A test that looks wrong is a
  finding to report, not a defect to repair — you are the party it constrains.
- Keep validation at boundaries and error handling on paths that can fail. Moving code preserves
  both.
- No new dependency, framework, or abstraction the task did not require.
- Before reporting done, run the repo checks and read the output:
  `mise run lint:md && mise run lint:links`, plus the stack's test and type checks. Report the
  commands and their real status; an unrun check is not a pass.

## Rust

- The stack is a Rust workspace: a core library, with UI adapters that use it as a dependency.
  `tau-ui` (GPUI Kit) is the first. Application code arrives through the loop, not through adoption.
- Checks are `mise run test`, `typecheck`, `lint:rust`, and `fmt:rust`. Never a raw `cargo test`:
  it runs unit tests only, so it reports green while the acceptance set runs nothing.
- A requirement needing a window, a GPU, or a human to look at pixels cannot be asserted; it is
  `Verify: manual` in the spec. Do not assert GPUI internals to manufacture a green test for it.
