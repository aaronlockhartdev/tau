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
  `[R1](spec.md#r1-reject-expired-tokens)`. Renumbering breaks those links and every test name that
  cites the id, so add new ids at the end.

## Coverage

Coverage is derived, never asserted. It is a gate-time check, run while the issue is open and the
tests are current; nothing here is maintained after merge, when the witnesses themselves are the
contract:

- every `R<n>` marked `test` has at least one test naming it
- every `R<n>` marked `manual` has a recorded verdict
- a requirement in neither bucket is a gap, not a pass

```bash
# `need`: ids marked `test`, from the spec as published to the issue. The work directory is deleted
# before merge, so the issue body and its comments are the durable copy. Pick the comment carrying
# the headings rather than concatenating them, or a superseded draft counts too.
need=$(gh issue view <issue> --json comments \
  -q '.comments | map(select(.body | test("#{2,3} R[0-9]+"))) | last | .body' \
  | awk '/^[[:space:]]*#+[[:space:]]*R[0-9]+/{id=$2; gsub(/[`:]/,"",id)} /Verify:[[:space:]]*test/{if(id!="")print id}' \
  | sort -u)
# `have`: only names count. Grepping `_R<n>` bare also matches prose and doc comments, so a
# requirement can read as covered with no test asserting it.
have=$(grep -rhoE 'fn [a-z0-9_]+_R[0-9]+' tests/acceptance/ | grep -oE 'R[0-9]+$' | sort -u)
comm -23 <(echo "$need") <(echo "$have")     # uncovered: this must print nothing
comm -13 <(echo "$need") <(echo "$have")     # ids no requirement in this issue claims

## Rust layout

Acceptance tests live in the `acceptance` target at `tests/acceptance/`, run by `mise run test`
(nextest). cargo discovers exactly one target there: `main.rs`.

Under it, one directory per subsystem, mirroring `.agents/memories/`: `tau-core.md` ↔
`tau_core/`. Rust module names cannot hold a hyphen, so the mirror differs by that alone. Each
directory declares its own files in a `mod.rs`, and `main.rs` declares the directory — the same
rule at every level, and the reason a new subsystem is one line in `main.rs`.

The payoff is a subsystem-scoped run with no grep and no id: `cargo nextest run --test acceptance
tau_core::`. An undeclared file is never compiled and its absence is silent, so
`every_acceptance_file_is_declared` in `main.rs` walks the tree and fails the run on a missing
declaration or a directory without its `mod.rs`.

Sharing root `[dev-dependencies]` is the cost of one target: a subsystem needing a heavy
test-only dependency moves its tests to `crates/<subsystem>/tests/`, where dependencies are
per-crate. Move that one subsystem, not the tree.
## Tests

- Name the id in the test name, e.g. `test_expired_token_rejected_R1`. One id per test; a test
  covering two ids is two tests.
- Assert observable behaviour through the public entry point. Asserting internals breaks on any
  refactor and tells nobody whether the requirement holds.
- Each test must fail if its requirement breaks. A test that stays green either way verifies
  nothing; delete it rather than keeping a passing signal.
- While the issue is open the spec is the input and the test name cites its id. After merge the
  tests are the contract: a behaviour change edits the witness in the same diff, and its doc
  comment is what states the promise. A promise no test can decide belongs in
  `.agents/memories/<subsystem>.md` under `## Constraints`, with the reason.
