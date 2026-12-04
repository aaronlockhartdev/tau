# Tests review — issue #3

Reviewer: `test-reviewer`, run against the working tree at `4d3da17` (branch `issue-3`). Inputs:
`spec.md` at that commit, `acceptance.md`, and `tests/acceptance/` — which is **uncommitted** at this
point (11 files, `main.rs` modified, ten untracked). 59 id-bearing `#[test]` fns across 10 suites
plus `util.rs`.

## Verdict

**Fail.** Two blockers, both derived from source and both measured, not read off the artifact. The
`acceptance` stage does not advance.

## Method, because the stage's gate is "coverage derived not claimed"

The reviewer did not trust `acceptance.md`'s counts and did not have to: `awk` over `spec.md` gives 26
`Verify: test` ids, `_R<n>` names in the tests give the same 26, and both `comm` directions are empty.
The artifact's "25 requirements, 58 tests" is stale — `R26` was added to the spec after it was
written. All 11 files are declared in `main.rs:15-24`; no `#[ignore]`, no `#[should_panic]`, no
`#[test]`-less fns; `cargo fmt --check` clean.

The stage's real constraint is that nothing here can be observed failing: `mise run test` is red at
`util.rs:15,20` with `E0432: unresolved import tau_core` because `crates/tau-core` does not exist
until `impl`. That red is correct here and is not a finding. It does mean the prior artifact's
"Typecheck evidence" carries the entire burden, and the reviewer tested that claim rather than
accepting it: the scratch mirror at `/tmp/tau-ac` (byte-identical test sources, all 12 files diffed)
gives 60 tests, 4 passed / 56 red — all 56 failing at `unimplemented!()`. **So no assertion in the
suite has yet been observed to fire.** Typechecking proves the tests compile against the surface and
nothing more.

To get real signal the reviewer wrote a spec-shaped stand-in driver, copied assertions out of the
tests verbatim, and varied one loop step at a time. Killed mutants — and these are the pass conditions
that matter for `impl` — for: the `EndTurn` substitution on stored `stop`, `Answer.text` built from
deltas instead of reported blocks, off-by-one and mis-reported `calls`, per-delta append rows, results
returned in completion order, executing a `Length` round's calls, and shortening `no such tool: <name>`.
Both blockers below are mutation-derived too.

## Blockers

**B1 — R5 is unsatisfiable as written.** `loop_control.rs:51-54` asserts
`requests[1].messages == transcript(&agent, SESSION)`, but that read happens *after the drain*, so it
includes the turn's final answering assistant message. The next assertion, `loop_control.rs:56-66`,
pins the same request to a 3-message literal (`user`, the `ToolUse` round, its `tool_result`). R5 says
"at that moment", which is the first claim's intent and the second claim's value. No implementation
satisfies both. Measured against the stand-in driver: the literal passes, the self-referential one
fails `left` 3 / `right` 4. R5 is therefore red for the fixture's read point, not for behaviour — the
worst kind of red at this stage, because `impl` cannot fix it by implementing anything.

**B2 — R16 looks for the crate one directory too high.** `r16_compile.rs:181-184` resolves
`CARGO_MANIFEST_DIR.parent()/crates/tau-core`. The acceptance harness *is* the workspace root package
(`Cargo.toml` declares `name = "tau"` at the root), so the manifest dir already contains `crates/`, and
`.parent()` walks past it — in this worktree to `…/.worktrees/crates/tau-core`. Built the spec's literal
layout in `/tmp/tau-layout`: the test fails there with `R16 cannot be decided: no tau-core crate at
/private/tmp/crates/tau-core`. It passed in the scratch mirror only because that mirror nests the
harness inside a workspace directory, which this repo does not. A layout assumption that survives only
in the mirror is exactly what a mirror is supposed to prevent.

The rest of `r16_compile.rs` is sound and should not be disturbed: positives exit 0, and the two
negatives raise distinct diagnostics — `E0061 this function takes 3 arguments but 2 arguments were
supplied` and `E0599 no associated function or constant named `default` found for struct `Config`` —
so a dependency-resolution error cannot masquerade as either, which is the failure mode the spec's
empty-`[workspace]` requirement exists to prevent.

## Should-items — real gaps, not blocking this stage

**S1 — R3/R19's joint "dispatched together" claim is unobserved.** Every concurrency fixture
(`util.rs:640-720`) completes by poll 2 and never blocks on core, so a `for` loop awaiting each call in
turn emits an identical event sequence and store order. `dispatch.rs:64` observes only log and store;
`streams.rs:74` asserts all `ToolCall`s precede the first `ToolResult` using tools that cannot make
that visible. Narrower than it looks: `Event::ToolCall` *is* pinned where a tool can stall
(`loop_control.rs:292`, an 8-round stream whose first item is a `ToolCall`), so the gap is the
conjunction — nothing forces concurrency rather than sequencing.

**S2 — transcripts are read through an inherent method no test exercises as a trait call.** Every read
funnels through `util.rs:166-178`, which calls `MemoryStore::messages` inherently; the `_R11` tests use
it inherent or via a turn. Were that method wrong, the "one assistant partial with `stop == Error`"
assertions (`failures.rs:315`, `:368`) could not fail.

**S3 — dead fixture surface.** `ProviderProbe::set_on_request`, `set_on_drop`,
`FailingStore::recorded`, `read_count`, `Round.calls` are never called. `set_on_request` matters beyond
tidiness: it looks like the intended way to witness the store at request time, i.e. B1's likely fix.

## Checked and clean

`R26` is genuinely covered, not merely named — the "one future per registration", "run the first call
twice", and "append as completed" mutants each fail a copied assertion. No `StopReason::Other`
behaviour is asserted; variants beyond R20's `Error` are set only by provider fakes. Both deliberate
non-claims are respected: `streams.rs:62` keeps the stored `stop: None`, and no test runs concurrent
turns on one `Agent`. Nothing asserts an `## Out of scope` item.
`never_polled_turn_appends_nothing_R21` is the only test that consumes no stream; the `Send` tests do
consume. 19 of 20 `CompletionRequest.messages` comparisons are against literals — the exception is
B1. The poisoned-lock recipes really poison, and `threads.rs:134` is a clean `Send + 'static` compile
failure against the surface, which is what R25's recipe expects.

## Disposition

Back to `test-author` with B1 and B2 named. Per the loop, the reviewer's findings are not fixed by the
orchestrator. The two should-items are recorded rather than folded into this round; S1 and S2 are
pinning gaps worth a pass once the suite is green and can actually be observed failing.

Unverified until `crates/tau-core` exists: every assertion in the suite. The mutation controls say the
assertions discriminate against a stand-in, not against a real implementation.
