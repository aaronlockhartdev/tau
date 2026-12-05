# tau-core

## Contract

- Every interface — `Provider`, `Tool`, `SessionStore` — is defined here, never in an adapter crate.
  A trait belongs where its argument and return types live, and those are core's; a trait in
  `tau-providers` or `tau-storage` would need a core-to-adapter edge, or a third crate holding the
  message model. Those crates own implementations, and any trait only they and their consumers
  speak. Issue #3's "interface in a separate crate" means the implementation, not the trait.
- `Agent::new(provider, store, config)` takes three arguments; `Config::new(max_calls)` is the only
  way to build a `Config`, and there is no `Config::default`. `DEFAULT_MAX_CALLS` is a suggested
  value core never applies on a caller's behalf. `Config` is `#[non_exhaustive]`, so a new field is
  additive.
- `Agent::prompt(&Arc<Self>, session, text) -> BoxStream<'static, Result<Event, CoreError>>` builds
  its turn body on the stream's first poll: a turn nobody polled appends nothing, not even the user
  message, and dropping the stream abandons the turn where it stands.
- The provider-call budget is snapshotted on that first poll, counts every `Provider::complete`
  call including the answering one, and is checked before the call and never before dispatch — so
  `set_config` reaches the next turn only, and the round that exhausts the budget still runs.
- Every `impl Provider` and `impl Tool` names `tau_core::async_trait` and `tau_core::BoxStream`, and
  tool arguments travel as `tau_core::Value`. Core re-exports those three so a consumer needs no
  dependency of its own and cannot link a second `serde_json` build.
- `SessionStore::append` answering `Err` leaves the session exactly as it was: no message appended,
  none altered. Core keeps no rollback of its own.
- Every `CoreError` variant renders non-empty, distinct `Display` text, so a consumer can show a
  failure without unwrapping.

## Constraints

- `tests/acceptance/tau_core/r16_compile.rs` compiles fixture consumers against `crates/tau-core` (trybuild; the
  sources and their `.stderr` snapshots live in `tests/ui/pass/` and `tests/ui/fail/`) and asserts the
  diagnostics E0061 for `Agent::new` arity and E0599 for `Config::default`. A changed `Agent::new`
  signature, a re-export the fixtures name, or wording rustc changes breaks a test that never runs that
  code, and the snapshot pins the whole diagnostic rather than the code alone — a substring grep for
  `E0061` would go green on any unrelated error carrying that code. Re-bless with `TRYBUILD=overwrite`
  and read the diff. It is the cheapest place a surface change goes red — over those two names only.
  Its own header, on `every_agent_names_its_own_provider_call_budget_R16`, says a hypothetical
  `Agent::with_defaults` *defeats* R16's promise that every agent names its own budget while leaving
  all three fixtures passing, so a budget-free constructor is a review question with no red test
  behind it and R16 is the citation for refusing one.
- The `Display` contract is *not* among those diagnostics: giving a `CoreError` variant an empty
  `#[error("")]` passes the acceptance suite — no fixture renders a `CoreError`'s own `Display`. Only
  `every_core_error_variant_renders_distinct_non_empty_text` in `src/tests.rs` fails, so a change
  that skips `cargo test -p tau-core` ships it.
- No `MutexGuard` is alive at any `await`: `with_store` in `src/turn.rs` is deliberately non-`async`
  so the guard dies before the caller's next poll point. A guard held across an `await` produces
  neither panic nor wrong answer — it produces `future cannot be sent between threads safely` at some
  distant call site, or a hang when the mutant deadlocks the suite (`_R22` in
  `tests/acceptance/tau_core/threads.rs`).
- A round's calls run together and their results come back in call order (`dispatch_all` in
  `src/stream.rs`). Measured: replacing `dispatch_all` with a sequential `for job in jobs { job.await }`
  compiles and fails only the two `_R3` witnesses in `tests/acceptance/tau_core/dispatch.rs` (interleaving log,
  and the pair whose second call finishes first) and `_R22`'s thread witness — core's own event order
  and store order are identical either way, so `cargo nextest run --test acceptance _R3` is what guards
  this, not the suite as a whole.
- `futures-util`, `futures` and any executor are absent from core because the loop runs on whichever
  thread polls it and spawns nothing — that is a behavioural contract, not a dependency preference,
  which is why `dispatch_all` is hand-rolled over `core::task` instead of `join_all`, and why
  `futures` stays a dev-dependency of the harness alone.
- `serde_json`'s `arbitrary_precision` feature is spelled with underscores; the hyphenated form
  fails resolution. It is enabled in `[workspace.dependencies]` so feature unification cannot drop
  it, and core re-exports the `Value` it uses so nothing quietly links a copy without it. Without
  the feature a call id above 2^53 round-trips through `f64` and core answers an id the provider
  never reported — silent corruption, not a build failure.
- The loop ends on the structural absence of `ContentBlock::ToolCall` blocks, not on the reported
  `StopReason`, because providers report the reason inconsistently (`_R5` in
  `tests/acceptance/tau_core/loop_control.rs`). The `EndTurn` substitution belongs to the emitted `Answer`;
  the stored message keeps what the provider reported.
- A round's assistant message is appended when that round reports `Completed`, before any tool
  dispatch (`_R2` in `tests/acceptance/tau_core/turns.rs`).
- `CompletionRequest.messages` is `store.messages(session)` read inside the loop at the moment the call
  goes out (`run` in `src/turn.rs`), so a message another consumer appended to that session between
  rounds is in the next request. A transcript carried forward from one read cannot satisfy R5: it holds
  only what this loop appended, which is indistinguishable from what it plans to append, and R5's
  equality is a claim about the store, so only a read of the store honours it. Cost: one `messages()`
  call per round *plus* the turn's start-of-turn read, so N+1 calls for an N-round turn. Mutating the
  `Vec` a request carries changes that request alone. A read that fails
  ends the turn at `CoreError::Storage` with nothing half-sent, like any other store failure (R15).
  `_R5` in `tests/acceptance/tau_core/loop_control.rs`.
- The turn's start-of-turn read stays first inside the same lock as the prompt append, and its value is
  discarded — only its ordering carries weight. A turn whose start-of-turn read fails records nothing at
  all, not even the prompt (R2, R15), and that holds only while the read precedes the append. Its
  position is load-bearing a second way: `FailingStore::fail_messages([0])` in
  `tests/acceptance/tau_core/failures.rs` numbers the read it refuses across the whole turn, so adding or moving a
  read before the loop silently redirects that fixture at a different read —
  `a_failed_start_of_turn_read_on_a_populated_session_keeps_the_recorded_transcript_R15` sidesteps the
  numbering for that reason; `the_store_is_never_held_across_a_provider_call` in `src/tests.rs` logs the
  read ordering too. Measured: a start that appends before it reads records the prompt on an
  unreadable session and fails both `_R15` read tests.
- A round that fails mid-stream still records exactly one `Role::Assistant` message with
  `stop == StopReason::Error`, and dispatches none of the calls it announced (`_R20` in
  `tests/acceptance/tau_core/failures.rs`). Which empty that message holds depends on arrival, not on the
  concatenation: no text delta records empty `content`, deltas whose concatenation is empty record one
  `ContentBlock::Text(String::new())`. `stream_round` accumulates `Option<String>` and `partial_message`
  takes `Option<&str>` because an empty delta is a delta that arrived — R19 forwards it unchanged as
  `Event::Text` — and reading the state off an accumulated `String` collapses the two. Measured:
  `Some("")` recorded as no content fails the two `_R20` empty-delta tests and the unit witness; `None`
  recorded as one empty block fails `a_failed_round_with_no_text_delta_records_no_content_R20`.
- A panic through `Tool::call` is outside the requirements and nothing catches it: R14 makes a tool's
  `Err` that call's answer, and an unwind is not an `Err`. Measured with a registered tool that
  `panic!`s: the panic escapes the poll that dispatches it, and that stream hands back nothing further
  — every re-poll unwinds again inside the turn body — so a consumer that catches one drops the stream
  instead of retrying it. Neither public lock is left poisoned and the next `prompt` on the same
  `Agent` runs its turn: the store holds exactly what persistence appended before dispatch (R2), the
  round's assistant `ToolCall` message with no `Role::Tool` result beside it — a transcript a provider
  rejects on replay, which is why `partial_message` in `src/turn.rs` refuses the same orphan for a
  failed round (R20). A stream dropped after a round's `ToolCall` item and before dispatch leaves that
  orphan by the same shape: the round's assistant message is durable, dispatch never starts, and the
  next `prompt` replays an unanswered call followed by a new user message. R21 keeps completed rounds,
  and rewriting history behind a consumer's back is the alternative, so that transcript is a consequence
  of the specified append/drop semantics rather than a defect. Were panics ever in scope, the fix is
  catching the unwind at the dispatch boundary and answering it the way R8 answers an `Err`;
  re-running the call re-enters a tool that never reported `Err`, so a retry is not recovery.
  R25 is the narrower promise that invites the opposite reading: it says a lock poisoned by someone
  else's panic does not end a turn, which says nothing about an unwind here.
- Open fixture gaps — their green is not coverage of these: no fixture drives a tool that panics, so
  neither swallowing that unwind at the dispatch step nor leaking it further is witnessed; transcript
  reads go through an inherent method no test calls as a `SessionStore` trait call;
  `SharedStore`'s own `SessionStore` contract is untested, so store-level behaviour is asserted only
  through `MemoryStore`; and `ProviderProbe::set_on_request` runs its hook inside the provider-state
  guard, so a hook that touches the probe self-deadlocks rather than witnessing anything. Also dead by
  grep — defined, zero call sites, kept quiet by `util.rs`'s `#![allow(dead_code)]`:
  `FailingStore::read_count` (the accessor that would pin the N+1 read cost above),
  `FailingStore::recorded`, and `ProviderProbe::set_on_drop`, the only `Drop` hook the harness offers,
  so an abandonment test can count a dropped stream but cannot assert anything about the moment it
  dropped.

## Verify

- `mise run test` — the acceptance suite plus core's unit tests.
- `cargo nextest run --test acceptance r16` — the compile-fact fixtures, before a surface change
  goes anywhere near a review.
- `cargo nextest run --test acceptance _R5` — a request that carries what the store holds at the moment
  the call goes out, including the write from a consumer outside the loop.
- `cargo nextest run --test acceptance failed_start_of_turn_read` — the read that precedes the prompt
  append, on an empty session and on a populated one.
- `cargo nextest run --test acceptance _R20` — the partial a failed round records, both empty states
  apart.
- `cargo test -p tau-core` — the 44 unit tests inside the crate, without compiling the harness.
- `cargo tree -p tau-core -e features -i serde_json` lists `serde_json feature "arbitrary_precision"`
  under `tau-core`.
- `mise run lint:rust` and `mise run typecheck` — the surface changes here break `Send` bounds and
  trait impls before they break an assertion.
