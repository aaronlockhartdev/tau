<!-- markdownlint-disable MD041 -->

## What this changes

Adds `crates/tau-core`: the message model, the `Provider` / `Tool` / `SessionStore` interfaces, and the
pull-based turn loop behind `Agent::prompt`, which streams a turn round by round and persists each round
as the provider reports it. Closes #3. Specified by the issue comment titled `## Loop stage: spec`
([record](https://github.com/aaronlockhartdev/tau/issues/3#issuecomment-7430370651)).

Nothing talks to a real model or a real database — `tau-providers` and `tau-storage` are separate issues.
Core ships `MemoryStore` and no network client, so all 112 tests run in-process with no task runtime:
core never spawns, and a turn runs on whichever thread polls it.

Two properties every caller can rely on, and the reason most of the surface looks the way it does:

- **Pull, never spawn.** `prompt` returns a `BoxStream` that does no work until its first poll, so a turn
  nobody reads appends nothing, not even the user message. Dropping the stream abandons the turn where it
  stands. `futures-util`, `futures` and every executor are absent from core by contract, which is why
  `dispatch_all` is hand-rolled over `core::task` rather than `join_all`.
- **Round-granular persistence.** A round's assistant `Message` is appended when the provider reports it
  `Completed`, before its tools run; each `Role::Tool` result follows in the model's call order; every
  request carries what the store held at the moment of the call, not a copy the loop carried forward.

### Public surface

| Item | Contract |
| --- | --- |
| `Agent<P, S>` | `new(provider, store, config)`, pub fields (`provider`, `store: Mutex<S>`, `tools`, `config: RwLock<Config>`), `set_config`, and `prompt(&Arc<Self>, session, text) -> BoxStream<'static, Result<Event, CoreError>>`. |
| `Config` / `DEFAULT_MAX_CALLS` | `#[non_exhaustive]`, `Config::new(max_calls)` is the only constructor and there is **no `Default`**; `DEFAULT_MAX_CALLS = 8` is suggested, never applied by core (R16). The budget is snapshotted on the stream's first poll, so a `set_config` between `prompt` and the first poll *is* seen by that turn (R24). |
| `Provider` | `async fn complete(&self, &CompletionRequest) -> Result<BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError>`. Back-pressure is the implementer's obligation and is documented, not enforced (see *Notes*). |
| `Tool` | `fn spec(&self) -> ToolSpec` and `async fn call(&self, &Value) -> Result<String, BoxError>`; `Err` text becomes that call's result and does not end the turn. |
| `SessionStore` | `append` / `messages`. An `Err` from `append` must leave the session exactly as it was — core keeps no rollback of its own, so R19's event/transcript agreement rests on that. `MemoryStore` implements it. |
| `Event` / `ProviderEvent` | The consumer stream (`Text`, `Thinking`, `ToolCall`, `ToolResult`, `Answer`) and the provider stream (`Text`, `Thinking`, `ToolCall`, `Completed { message }`), ending in `Answer` or exactly one `Err`. |
| Model | `Role`, `Message`, `ContentBlock` (incl. `Reasoning { text, signature, redacted }`), `ToolCall`, `ToolSpec`, `CompletionRequest`, `StopReason` (`#[non_exhaustive]`, `Other(String)` verbatim), `CoreError`, `BoxError`. |
| Re-exports | `Value`, `BoxStream`, `async_trait`, so an `impl` needs no dependency of its own and cannot link a second `serde_json` that lost `arbitrary_precision`. `block_on` is deliberately *not* re-exported — it is a harness tool. |

## Requirements covered

26 requirements, all `Verify: test`, none reclassified, none dropped. Witness counts are id-bearing test
names in `tests/acceptance/` at this HEAD.

| R | Requirement | Witnesses |
| --- | --- | --- |
| R1 | A provider answer with no tool calls ends the turn | 4 |
| R2 | The session records every message the turn produces, in order | 2 |
| R3 | Calls in a round dispatch concurrently, results in call order; a `Length` round's calls are failed, not run | 7 |
| R4 | A tool result answers the call it came from | 1 |
| R5 | The loop re-asks until a round asks for no tool calls | 4 |
| R6 | The provider sees every registered tool, in registration order | 2 |
| R7 | A call naming no registered tool is answered with an error | 1 |
| R8 | A failing tool is answered with its error text | 1 |
| R9 | The turn stops at the provider-call limit | 3 |
| R10 | A provider that cannot start a round ends the turn | 1 |
| R11 | An unknown session has no messages | 2 |
| R12 | Sessions in one store are isolated | 2 |
| R13 | An agent with no tools sends an empty tool list | 1 |
| R14 | A tool-call failure does not end the turn | 1 |
| R15 | A session-store failure surfaces as a storage error | 6 |
| R16 | Every agent names its own provider-call budget (compile facts) | 1 |
| R17 | The loop never synthesises a `Role::System` or `Role::Developer` message | 1 |
| R18 | A second turn on an append-log session replays the stored history | 1 |
| R19 | A turn is a stream that ends once, with `Answer` or one error | 6 |
| R20 | A provider stream failing mid-round keeps what arrived and dispatches nothing | 7 |
| R21 | A turn makes no progress until read, and stops when abandoned | 2 |
| R22 | A turn runs on whichever thread drives it | 3 |
| R23 | Provider-reported blocks are stored and replayed untouched | 2 |
| R24 | Configuration reloads at turn boundaries, never mid-turn | 2 |
| R25 | A poisoned lock does not end a turn | 3 |
| R26 | A round naming one registered tool twice dispatches both calls | 1 |

Coverage is derived in both directions, not asserted: the set of `### R<n>` ids in the spec and the set of
`_R<n>` suffixes in the acceptance suite are equal, both `comm` directions empty (67 id-bearing tests plus
`every_acceptance_file_is_declared`, which keeps an undeclared test file from vanishing silently). No
requirement is deliberately unimplemented.

## Tests

**Acceptance suite** — `tests/acceptance/`, one Cargo target (`main.rs` declares the modules):

| File | Pins |
| --- | --- |
| `turns.rs` | R1, R2, R17, R18, R21 |
| `dispatch.rs` | R3, R4, R6, R7, R8, R13, R26 |
| `loop_control.rs` | R5, R9, R24 |
| `failures.rs` | R10, R15, R20 |
| `streams.rs` | R2, R19 |
| `ordering.rs` | R1 |
| `threads.rs` | R22 |
| `poison.rs` | R25 |
| `session.rs` | R11, R12 |
| `blocks.rs` | R23 |
| `r16_compile.rs` | R16 |
| `util.rs` | fixtures (`MemoryStore`, `FailingStore`, `ProviderProbe`, `ExternalStore`, `SharedStore`) |
| `main.rs` | module declarations + the guard test |

**Manual-only requirements: there are none, and so no manual verdicts are owed.** This spec has zero
`Verify: manual` requirements — 26, all `Verify: test` (`grep -c "^Verify: test" spec.md` → 26,
`grep -c "Verify: manual" spec.md` → 0). The `review` gate asked for a verdict on every manual requirement;
against this spec the correct answer is *none to judge*, not a missing verdict. Nothing on this branch waits
on a human for a requirement that was marked manual.

**Unit tests** — 44 in-file `#[cfg(test)]` tests in `crates/tau-core/src/tests.rs`, run by `mise run test`
and reachable alone via `cargo test -p tau-core`. None of them carries an `_R<n>` suffix, which is
deliberate (see note 2 under *Notes for the human*).

**Mutation evidence.** The pre-PR review built mutants in a scratch copy and ran the full 112-test suite
against each. Its table (`review.md`, *What I verified by mutation*) lists **28 mutants across 17
requirements, none surviving**. Two counts in that artifact's prose say 25 mutants over 15 requirements, so
the prose is one revision behind its own table — the table is the evidence, and the mismatch is stated rather
than smoothed over. Cases that pass vacuously under a weaker suite: R5's carried-transcript regression (9
tests), R3's `dispatch_all` made serial (7), R4's event text differing from stored text (21), R2's round
appended after its dispatch (25), R19's duplicated `Answer` (17), R22's worker-thread dispatch (32), and R11's
unseen-session-as-error (88). R1's true append-after-answer reversal is killed by
`an_unwritable_answer_is_never_emitted_R1`, the only witness that bites, because a terminal push never parks
and so a consumer-side read cannot see the ordering.

## Reviewer: things a machine did

Stages, in order, each an independent pass:

- [x] Spec reviewed adversarially — multiple independent rounds; every round but the first returned blockers
      and the final text cleared them. Two things a reader should know rather than infer: the `spec-review.md`
      now on the record
      ([issue comment](https://github.com/aaronlockhartdev/tau/issues/3#issuecomment-7430370869)) narrates
      rounds through *fail* at `91e7e22` and has no pass line, while the stage's own posting of the same
      review reads `Verdict: pass` against `e8b6ab8`; and R26 (`6051c5c`, 26 ids) was added **after** both,
      so it was not the text any reviewer pass read. `stage/spec-reviewed` has carried it since. The
      requirements were then pinned again before any code existed — see the next item, whose round 1 was a
      **fail** on two blockers that came out of reading the suite against R1–R26.
- [x] Acceptance tests reviewed for coverage **before** implementation — `tests-review.md`, round 1 fail
      (two blockers, both re-verified as fixed), round 2 **pass**.
      [Record](https://github.com/aaronlockhartdev/tau/issues/3#issuecomment-7421955337)
- [x] Implementation reviewed — `review.md`, **pass, zero blockers**, with the 28-mutant table above.
      [Record](https://github.com/aaronlockhartdev/tau/issues/3#issuecomment-7430258716)

Also present on the issue: `acceptance.md`
([record](https://github.com/aaronlockhartdev/tau/issues/3#issuecomment-7430371088)) and `rationale.md`
([record](https://github.com/aaronlockhartdev/tau/issues/3#issuecomment-7430371296)).

The one reviewer blocker that ever existed was a misreading by the reviewer (`B1`, "the memory's R16
citation points at a test that does not exist") and is **retracted in full** in `review.md`, with the
correct grep output — not downgraded to a Should.

**Did the coder modify acceptance tests?** Not in the implementation commit (`463764e feat(tau-core)` touches
only `crates/`), but the acceptance suite is not untouched by the branch, and the diff is the control, so
here is exactly what to look at:

- `6360b5f build` — PR #8's workspace clippy policy, reaching `tests/acceptance/main.rs` (7/1) to put a
  `reason` string on the pre-existing `non_snake_case` allow. No assertion touched.
- `40a3cfb test(acceptance)` — clippy fallout in `r16_compile.rs` (9/1) and `util.rs` (23/5). The deleted
  lines are `.expect()` calls on lock guards rewritten for `PoisonError`; no assertion added, removed or
  edited.
- `440318c test(tau-core)` — **added** a second R1 witness (`ordering.rs`, 122 new lines); deleted lines are
  confined to the crate's own unit-test module.
- `b1e7624 test` — **added** witnesses for two cases the pre-PR review raised: R5's store-as-source and
  R20's empty-delta states: 562 added lines across `failures.rs` (318), `loop_control.rs` (157) and `util.rs`
  (87), zero deleted in `tests/`.
- `9e7c63a docs` — comment-only edits in `tests/` (a stale cross-reference and a preamble that described the
  pre-implementation tree). No assertions touched.

So: after the implementation landed, the acceptance suite gained witnesses and lost none. That direction is
the safe one; a witness added after seeing the code is a witness whose target was known, which is why it is
stated rather than left to be inferred.

## Evidence

Every gate below was run in this worktree, clean tree, during this session, against the implementation tree
(`9e7c63a`). Two commits sit on top of it and neither touches Rust: the one that adds this file, and the one
that prunes `.agents/work/`. The Rust gates therefore hold unchanged at the head you are reviewing, and the two
Markdown gates move with the file count — reported both ways, below, so no number here surprises you when you
re-run it. No output here is copied from an artifact.

### `mise run test` → 112 passed, 0 skipped

```text
$ mise run test
[test] $ cargo nextest run --workspace --no-tests=fail
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.01s
 Nextest run ID 13528679-c91e-4e9e-bd6b-ae9c1e849afd with nextest profile: default
    Starting 112 tests across 2 binaries
        PASS [   0.009s] (  1/112) tau::acceptance dispatch::call_naming_no_registered_tool_is_answered_with_an_error_R7
        ...
        PASS [   6.994s] (112/112) tau::acceptance r16_compile::every_agent_names_its_own_provider_call_budget_R16
────────────
     Summary [   7.013s] 112 tests run: 112 passed, 0 skipped
exit 0
```

Breakdown verified from the run log, not from a document: 68 tests under `tau::acceptance`
(67 id-bearing across R1–R26 + the module-declaration guard) and 44 under `tau-core tests::`.

### `mise run lint:rust` → exit 0, and it re-checks rather than replaying a cache

```text
$ mise run lint:rust
[lint:rust] $ cargo clippy --workspace --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.06s
exit 0
```

That output is a warm cache, which is not evidence. So the sources were touched and clippy re-ran:

```text
$ touch crates/tau-core/src/*.rs tests/acceptance/*.rs
$ cargo clippy --workspace --all-targets -- -D warnings
    Checking tau-core v0.1.0 (/Users/aaron/agents/tau/.worktrees/issue-3/crates/tau-core)
    Checking tau v0.1.0 (/Users/aaron/agents/tau/.worktrees/issue-3)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.21s
exit 0
```

### `mise run typecheck` → exit 0

```text
$ mise run typecheck
[typecheck] $ cargo check --workspace --all-targets
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.06s
exit 0
```

### `cargo fmt --all -- --check` → exit 0

```text
$ cargo fmt --all -- --check
exit 0     # no output, run after the touch above
```

### `mise run lint:md` → exit 0

```text
$ mise run lint:md
[lint:md] $ rumdl check .

Success: No issues found in 23 files (10ms)
exit 0
```

The count tracks the tree. rumdl reads every `.md` outside `.github` (`.rumdl.toml` excludes that directory):
21 when `review.md` recorded the gate, 23 with this file present, and **16 at the head you are reviewing**,
because the last commit prunes the work directory along with it. `mise run lint:md` is clean at all three. The
pre-commit hook runs `rumdl check` against staged `.md` files, so this body is linted again on the way in,
which is how two hits in an earlier draft (the forbidden-terms list bans `this PR` and other temporal prose)
got caught before the commit rather than after. One `MD041` disable comment sits at the top because the body
follows the PR template, whose first line is `##`.

### `mise run lint:links` → exit 0, **vacuously**

```text
$ mise run lint:links        # before this body existed in the tree
[lint:links] $ lychee --offline --config lychee.toml .
🔍 0 Total (in 28ms) 🔗 0 Unique ✅ 0 OK 🚫 0 Errors
exit 0
```

Zero links, so zero coverage — but that was the tree before this body. With `pr.md` in place:

```text
$ mise run lint:links        # offline, with this body present
🔍 6 Total (in 22ms) 🔗 6 Unique ✅ 0 OK 🚫 0 Errors 👻 6 Excluded

$ lychee --config lychee.toml .   # the online pre-push variant, 2.0s
🔍 6 Total (in 1s 950ms) 🔗 6 Unique ✅ 6 OK 🚫 0 Errors
```

Six links, all of them the issue-record URLs in the *Reviewer* section. Offline they read as `Excluded`,
because `--offline` skips remote URLs entirely; the online run the `pre-push` hook uses resolves all six.

Then the pruning commit deleted this file, and the count went back to zero:

```text
$ mise run lint:links        # at the head you are reviewing
🔍 0 Total (in 22ms) 🔗 0 Unique ✅ 0 OK 🚫 0 Errors
```

That is the honest shape of it: the only crawlable links this branch ever added were in a file whose own commit
removes them, so **after a merge `lint:links` is vacuous again**. See note 1.

### `cargo test -p tau-core` → 44 passed

```text
$ cargo test -p tau-core
running 44 tests
test result: ok. 44 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

See note 2 below for what this is *not*.

### `mise run doctor` → `ready`, exit 0

```text
$ mise run doctor
  ok   prek prek 0.6.0 (1127217ab 2026-12-01)
  ok   lychee lychee 0.24.2
  ok   rumdl rumdl 0.3.10
  ok   betterleaks betterleaks version 1.10.1
  ok   commitlint commitlint version v0.13.0
  ok   gh gh version 2.106.0
  ok   jq jq-1.7.1-apple
  ok   cargo cargo 1.100.1 (3acc79c0c 2026-11-05)
  ok   cargo-nextest cargo-nextest 0.9.152 (26ebeda79 2026-11-13)
  ok   hook installed: pre-commit
  ok   hook installed: commit-msg
  ok   hook installed: pre-push
  ok   core.hooksPath unset (prek owns the hooks dir)
  ok   gh authenticated
  ok   origin exists
  warn global commit.gpgsign=true; subagents cannot answer a passphrase prompt
  ok   config: prek.toml
  ...
ready
exit 0
```

One `warn`, benign here: `commit.gpgsign=true` globally, which is why commits on this branch were made with
`commit.gpgsign=false` for the sign-off path a subagent cannot answer. Nothing else in the doctor output is
a warning.

## Docs

- [x] `.agents/memories/tau-core.md` added — the subsystem contract (constructor shape, budget snapshot,
      `append`-failure semantics, the no-`await`-under-`Mutex` rule, `arbitrary_precision`, panic behaviour)
      plus a `Verify` list of the commands that catch each.
- [x] No fact duplicated across two docs. The memory links to requirement ids rather than restating them, and
      the design *why* lives in `rationale.md` on the issue, not in the memory.
- [x] Doc/code inconsistencies: none left unresolved silently. Two found by the pre-PR review were fixed here
      rather than parked — the `dispatch_all` cost note stated the wrong axis, and the per-turn store-read
      cost was short by one (`messages()` runs N+1 times for an N-round turn). Both corrected in code comments
      and the memory, in `9e7c63a`, with the figures re-measured rather than copied.

## Notes for the human

Four things you need in order to read the greens above correctly, then what is not covered.

**1. `mise run lint:links` green has meant nothing on this repo, up to and including `main`, and it means
nothing again the moment this merges.** It resolves **0 links** repo-wide (`🔍 0 Total`) and so cannot fail, in
either direction. This body briefly made it non-vacuous, by contributing the only six crawlable links in the
repo, and the pruning commit took them back. Do not read that green as link coverage. The config is not the problem:
`lychee.toml` sets `hidden = true`, `no_ignore = true` and `include_fragments = "full"`, and a control run in
`/tmp` with three Markdown links resolved all three and reported the dead one (`🔍 3 Total … 🚫 2 Errors`),
so the tool and its settings work. The cause is that the repo has no crawlable Markdown link: scanning every
tracked `.md` finds two `[text](target)` occurrences and neither is a link — one is an inline code span in
`.agents/skills/conventions-acceptance/SKILL.md:25`, the other is a Rust intra-doc link in
`crates/tau-core/src/traits.rs:9`, and lychee does not crawl Rust sources. Pre-existing (`git log main..HEAD
-- .agents/skills/` is empty), so not this change's regression, and unchanged by it once the work directory is
pruned.

**2. `cargo test -p tau-core` is not a trybuild suite.** There is no trybuild dependency anywhere in the repo
(`git grep -i trybuild -- .` hits only prose; `Cargo.lock` carries none). R16's compile-fail fixtures are
`std::process::Command` running `cargo check --manifest-path` on three throwaway crates generated in
`std::env::temp_dir()` (`tests/acceptance/r16_compile.rs`), and they run under `mise run test` — that is the
6.99 s test at the tail of the nextest run above. What `cargo test -p tau-core` gives you instead is the 44
unit tests, and running it alone gets you **no R16 coverage at all**. The unit tests are in-file
`#[cfg(test)]` modules, which is what R16's prose asks for, and they are deliberately not `#[path]`-included
into the acceptance target, so they never see that target's `#![allow(non_snake_case)]`. Consequence worth
knowing: a test named `..._Rn` in `crates/tau-core/src/tests.rs` is **not** an acceptance test, and the
mechanical `_R<n>` coverage grep covers the acceptance suite only.

**3. One orphan risk, inherited from the spec, not introduced here.** Drop the stream between a round's
`ToolCall` item and its dispatch and the session is left with a last message of `assistant` carrying
`tool_calls` and no `Role::Tool` result beside it — a transcript most provider APIs reject on the next turn
(Anthropic: last message must be `user`; OpenAI: a `tool_calls` message with no matching replies). The
pre-PR review reproduced it exactly: `[User, Assistant{ToolCall c1, stop: ToolUse}]`, the tool entered 0
times, and the next `prompt`'s first request replays that orphan followed immediately by a new `User`
message. R21's literal wording *demands* this intermediate state — a dropped stream keeps what completed and
records nothing that had not been appended — so core cannot repair it without rewriting history behind the
consumer's back and breaking R2. Core stores what the turn recorded. Whoever writes an adapter that can
resume across abandonment has to decide what to do with the orphan, and this is the note saying so. Not a
defect in this diff; a contract to be aware of before the first provider adapter is written.

**4. PR #8 is already inside this branch — close it, don't merge it.** `6360b5f build: make clippy strict,
warn-only, with tests exempted per-context` is an ancestor of `issue-3` (`git merge-base --is-ancestor
6360b5f HEAD` → true; merged in at `d7de1a6`), so merging this change makes #8 a no-op. Close it after this one
lands. PR #7 (`chore/no-coauthor-trailer`) is genuinely separate — its tip `6581427` is not an ancestor of
this branch — and is unaffected either way.

### What is *not* covered

Green here is not coverage of everything. The gap list below is the honest state at this HEAD, carried
forward from the acceptance artifact and the review (the two are consistent); the full narrative is in
`acceptance.md` § *Gaps* on the issue.

- **Nothing drives a tool that panics.** R14 makes a tool's `Err` that call's answer; an unwind is not an
  `Err` and nothing catches it, so the panic escapes the poll that dispatches it and the stream is spent.
  Neither swallowing it at the dispatch step nor leaking it further is witnessed. The behaviour is documented
  in the memory and on `prompt`; a test for it would pin an out-of-scope contract.
- **Nothing bounds tool calls within one round.** A provider reporting 50 000 calls in a round allocates
  50 000 jobs. Measured: 100 000 jobs in one round complete in 5 ms, so this is an allocation-count question,
  not a latency or memory cliff. The `shortcut:` note on `dispatch_all` records the real exposure (rescans
  scale as `jobs × passes`: 65 536 uniform, 2 050 048 with one job parking 1000 times).
- **Transcript reads go through an inherent method**, not through a `SessionStore` trait call, in the harness
  paths that read back a transcript; and **`SharedStore`'s own `SessionStore` contract is untested**, so
  store-level behaviour is asserted only through `MemoryStore`.
- **R11/R12 are partly store-internal.** Two of their four tests call `MemoryStore` directly and need no
  `Agent::prompt`, so they cannot go red at the impl stage — a `MemoryStore` bug there would also break every
  turn-driven test. "Covered" flatters them; the turn-driven halves are the load-bearing ones.
- **R16 sees two names and no more.** The fixtures assert E0061 for a two-argument `Agent::new` and E0599 for
  `Config::default()`. A hypothetical `Agent::with_defaults(provider, store)` would defeat R16's wider promise
  with all three fixtures still in their expected state, and no test here can reach for a constructor it does
  not name. No budget-free constructor exists today (`grep "pub fn" crates/tau-core/src/lib.rs` →
  `Config::new`, `Agent::new`, `Agent::set_config`, `Agent::prompt`); the fixture header states the hole, so
  the next reviewer sees it too. R16 also does not exercise `DEFAULT_MAX_CALLS` beyond naming it.
- **Nothing pins how many times the loop reads the store.** R5 constrains what a request *equals* at the
  moment of the call, not the read count, so an implementation that reads once per turn satisfies every count
  assertion here. Related: a mid-turn `messages` failure after the first is untestable through the public
  surface for the same reason — R15 would have to name the read first.
- **R21's abandonment clause is asserted at one drop point** (after the second round's first delta, checking
  transcript, request count, and that the provider's stream was dropped), plus the never-polled case.
  Abandonment elsewhere in a turn is not enumerated.
- **R22 cannot show the absence of a spawn.** Thread identity across a turn and `Send + 'static` are the
  assertable consequences; "core never spawns" is rationale, witnessed indirectly by a tool that returns
  `Pending` recording the driving thread on every poll.
- **No test asserts a provider's back-pressure obligation.** `Provider::complete` must not buffer unbounded
  frames behind its stream; that is documented on the trait and is not a requirement, so no test exists.
- **R18 and R5 assume an append-log store.** A compaction-aware store needs the derived-replay path that is
  issue #6's; no test here claims otherwise.
- **Three harness accessors are dead** (`FailingStore::recorded`, `FailingStore::read_count`,
  `ProviderProbe::set_on_drop`) with zero call sites each, kept quiet by `util.rs`'s `#![allow(dead_code)]`.
  `read_count` is the one that would pin the N+1 read cost, and `set_on_drop` is the only `Drop` hook the
  harness offers, so an abandonment test can count a dropped stream but cannot assert about the moment it
  dropped. Recorded in the memory's gap list rather than wired up, since calling them just to silence dead
  code would assert nothing.
- **Two requirements are pinned thin:** R24's "snapshot on the first poll, not inside `prompt`" rests on 2
  tests, and R3's "first registration wins" on 1. Both are witnessed today; this is fragility against a
  future tidy-up, not missing coverage.
- **Harness footgun, found while probing:** `Agent::store` is a plain `Mutex` and the harness offers two doors
  into it, so a test that reads the transcript while holding that lock self-deadlocks. One reviewer probe hung
  for 900 s this way and was initially misread as a core defect; taking the count, dropping the guard, then
  reading finishes in 0.00 s. No core defect — but the next test author will hit it.

### Verdicts only a human can give

Nothing here is a `Verify: manual` requirement — there are none, so the gate owes none. These are two
judgements the suite cannot reach and the reviewer explicitly declined to settle, both documented and neither
triggered by this diff:

- **The orphaned-`ToolCall` contract.** Is a transcript core can produce and cannot repair (note 3) acceptable
  as a public contract, with the repair living in the adapter that resumes across abandonment? The reviewer
  judged it defensible-but-underspecified; the memory and `prompt`'s doc comment now state the shape.
- **R16's documented hole.** A budget-free constructor named something other than `Agent::new` would defeat the
  requirement with no red test behind it. Today none exists. Accept the documented gap, or ask for a fourth
  fixture that greps the surface — which is a review question, not a test failure.

### Where the handoff brief and the tree disagree

Every claim above was run or read at `9e7c63a`. Four points from the handoff needed correcting on the way;
listed because a reader who trusts the summary should know which version is the tree's.

- **`lint:links` is not "fixed by six" — it is vacuous before and after.** This file put six Markdown links in
  the tree while it existed (offline `🔍 6 Total … 👻 6 Excluded`, online `✅ 6 OK`), and the pruning commit
  deleted them, so the head you are reviewing reports `🔍 0 Total` again. The warning stands permanently.
- **`spec-review.md` on the record has no pass line.** Its opening section reads `Fail at every round so far`,
  narrating rounds up to `91e7e22`. The same review posted by its own stage reads `Verdict: pass` against
  `e8b6ab8`, and `stage/spec-reviewed` has been on the issue since. So "spec-review passed" is true of the
  gate and not of the artifact text a link now shows; the reconciliation preamble on the comment says exactly
  that (read the label for the verdict, the file for the content). Related counts drift the same way: the
  artifact's header says 25 requirements and `acceptance.md`'s prose says 25 requirements / 58 tests, while
  `spec.md` at this HEAD has 26 headings and the suite has 67 id-bearing tests. R26 arrived in `6051c5c`, after
  the last recorded review pass, and `tests-review.md` is the artifact that re-derived the set at 26.
- **The review's own prose under-counts its mutant table.** It says 25 mutants against 15 requirements; its
  table has 28 rows across 17 requirements. I quoted the table.
- **Gate file counts move, obviously, and one recorded number does not line up.** `review.md` records
  `rumdl check .` at 21 files; this HEAD reports 23. Two Markdown files landed after that gate ran. I did not
  chase the arithmetic further than that, because the gate result (clean) is what matters and I re-ran it.

### Two smaller things

- **`Tool::call`'s future is not `'static`.** The spec's surface-block rationale blamed `Box` vs `Arc`; the
  constraint is the borrow of `args`, and boxing the tool doesn't touch it. Core works around it by holding the
  `Value`s in its own frame and polling borrowed futures, so nothing is unimplementable and no requirement
  changed — but the rationale text on the issue is wrong, and a provider author reading it toward
  `Vec<Pin<Box<dyn Future + 'static>>>` hits E0597/E0716.
- **Three source comments point at `.agents/work/3-tau-core-minimal/spec.md`** (`Cargo.toml:35`,
  `crates/tau-core/Cargo.toml:8`, `tests/acceptance/util.rs:3`). The last commit of this branch deletes that
  directory, so those become historical pointers. Not links, so `lint:links` does not care (it cares about
  nothing today); noted so the next reader knows the file is on the issue, not gone.

### Re-run at the head you are reviewing

After both follow-up commits, on the tree with `.agents/work/` gone:

```text
$ cargo fmt --all -- --check          exit 0
$ mise run lint:md                    Success: No issues found in 16 files (7ms)
$ mise run lint:links                 🔍 0 Total … 🚫 0 Errors
```

The Rust gates ran against the implementation tree and the last two commits add and remove one Markdown file,
which is why they are not repeated there.

### Housekeeping for the merge

The commits carry `Refs: #3` as a footer (commitlint only registers that token, and `#` as its value prefix);
the body's `Closes #3`, above, is what closes the issue on merge.

This branch's **last commit deletes `.agents/work/3-tau-core-minimal/`**, per the loop's Finish step. All six
artifacts — `spec.md`, `spec-review.md`, `acceptance.md`, `tests-review.md`, `review.md`, `rationale.md` — are
posted in full to #3 with the links in the *Reviewer* section, and each posted comment was diffed against its
file at this HEAD: content-identical apart from the reconciliation preamble GitHub carries and the heading the
stage template adds. Nothing on the record is lost by the deletion, so read the links above rather than
wishing the directory were still there.
