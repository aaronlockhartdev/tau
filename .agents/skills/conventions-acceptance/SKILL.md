---
name: conventions-acceptance
description: The R<n> requirement format and Verify test/manual classification. Preloaded into
  the roles that write or judge specs and acceptance tests.
disable-model-invocation: true
---

# Acceptance conventions

## Requirements

Each requirement is one heading and one `Verify:` line:

```markdown
### R1: Reject a token older than its expiry
Verify: test
```

- `R<n>` is written literally, digits, no zero padding. It is a lookup key, not prose.
- `Verify:` is `test` or `manual`, exactly one, on every requirement.
- `manual` means no test can decide it: layout, latency felt by a human, anything needing
  judgement. It is not a place to put work nobody wants to write.
- One requirement per behaviour. Two behaviours in one heading means two ids.
- The heading is a link target: `### R1: Reject expired tokens` is written
  `[R1](spec.md#r1-reject-expired-tokens)`. Renumbering breaks those links, so add new ids at the
  end.

## Coverage

Coverage is derived, never asserted:

- every `R<n>` marked `test` has at least one test naming it
- every `R<n>` marked `manual` has a recorded verdict
- a requirement in neither bucket is a gap, not a pass

```bash
grep -rn '\bR[0-9]\+\b' <test paths>     # which ids appear
grep -c 'Verify: test' spec.md           # how many must appear
```

## Tests

- Name the id in the test name, e.g. `test_expired_token_rejected_R1`. One id per test; a test
  covering two ids is two tests.
- Assert observable behaviour through the public entry point. Asserting internals breaks on any
  refactor and tells nobody whether the requirement holds.
- Each test must fail if its requirement breaks. A test that stays green either way verifies
  nothing; delete it rather than keeping a passing signal.
- Acceptance tests outlive the implementation. Changing one requires the spec to change first.
