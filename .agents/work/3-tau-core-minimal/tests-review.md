# Tests review — issue #3

Reviewer: `test-reviewer`, run against the working tree at `4d3da17` (branch `issue-3`). Inputs:
`spec.md` at that commit, `acceptance.md`, and `tests/acceptance/` — uncommitted at round 1, so
round 2 re-ran against the tree pinned at `02c56d1`. 59 id-bearing `#[test]` fns across 10 suites
plus `util.rs`.

## Verdict

**Fail** at round 1, reading the tree at `4d3da17`; **pass** at round 2, reading the commit `02c56d1`
that carries the fixes. The stage advances on round 2. The sections below narrate the rounds in order,
so the verdict and blockers under round 1 describe the tree before the fixes landed.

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

## Round 1 blockers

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

## Round 1 should-items — deferred, not folded into the fix round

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

## Round 2 — pass

Run at `02c56d1` by a fresh reviewer rather than a resume of the first, and asked to re-derive rather
than audit the fix author's evidence tables. Its scratch mirror (`/tmp/rev3`) built `tau-core` from the
spec's surface block and copied the suite in byte-for-byte, so the driver is the reviewer's, not the
author's.

**B1 closed, measured.** The `_R5` test is green against that driver. Four mutations, each killed by
the assertion belonging to the requirement it breaks rather than by a compile or fixture error: a stale
snapshot (store read once and reused) fails the request-time comparison with the assistant round and
tool result missing from the left; `messages: []` fails at request 1; appending before `complete` fails
with the fourth message appearing only on the witness side; and the joint case — fixture reads empty
*and* core sends empty — still fails on content, at the 3-message literal. That last one is what makes
the witness non-self-feeding: an empty-equals-empty pass is impossible. Deadlock-independence was
re-measured without the author's `/tmp` file, holding the store behind an outer `Mutex` across an
`await` and reading through `StoreView` (succeeds) against a `try_lock` counterfactual (blocked).

One correction to how the ordering guard should be read: `index` comes from the fake's own counter, so
that assertion certifies the *fixture* fires once per `complete`, not that core called once. Core's call
count is pinned separately by `requests.len() == 2`. Both hold; they just don't prove the same thing.

**B2 closed, measured.** `cargo metadata` in this worktree confirms the acceptance target's package
manifest *is* the workspace root, so the join lands where the spec puts the crate. Green in the mirror,
still green with `[workspace] members = ["crates/tau-core"]` added (the fixtures' empty `[workspace]`
tables hold), and fails naming the path and `TAU_CORE_PATH` when the crate is removed. The negatives
stay distinct, and a bad dependency path exits 101 with `failed to load manifest for dependency`, which
contains neither `E0061` nor `E0599` — so a resolution failure cannot impersonate an R16 result.

**Coverage re-derived at round 2**: 26 needed, 26 present, `comm` empty both directions; 59 id-bearing
tests plus the guard. Zero `Verify: manual`, so no manual verdict is owed. The post-drain read trap was
swept again and the four other `requests[*].messages` sites compare against literals on single-request
turns. R26 still discriminates — a sequential driver dispatches both calls and still fails on
call/result interleaving. Both non-claims still respected; grep for out-of-scope vocabulary
(`tool_retries|Usage|cancel|deadline|backoff|subagent|mcp`) hits nothing.

**New should-items, none blocking.** SH1: `set_on_request` runs its hook inside the provider-state
guard, so a hook touching the probe would self-deadlock — move the call out. SH2: S3 only partly
closed; `set_on_drop`, `FailingStore::recorded`, `read_count`, `Round.calls` still unused, while
`set_on_request` is now live. SH3: `SharedStore`'s own `SessionStore` contract is untested, so the
store-level requirements remain asserted only through `MemoryStore` — adjacent to deferred S2.

## Disposition

Round 1 went back to `test-author` with B1 and B2 named; per the loop the orchestrator does not fix a
reviewer's findings. Both came back fixed and were re-verified independently. The stage advances to
`stage/tests` and `stage/tests-reviewed`, which is two labels, and that is what `loop:stage` does: it
only ever adds, never removes. `labels.tsv` says an issue carries exactly one `stage/*` at a time, so
either the tool or that comment is wrong. It is not this stage's business and nothing in the loop reads
the earlier ones, so it is left as found and noted here.

Deferred and still open, for a pass once the suite is green and failures can be seen rather than
inferred: S1 (nothing forces concurrent dispatch rather than sequencing), S2 (transcripts read an
inherent method no test calls through the trait), SH1, SH2, SH3.

Unverified after both rounds, and this is the standing caveat for `impl`: no assertion in this suite has
run against a real `tau-core`. Every control here drove a spec-shaped stand-in, so what is established is
that the assertions discriminate, not that they pass.
