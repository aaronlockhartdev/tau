# Rationale cut from spec.md

> Frozen extract, not a living document. `spec.md` is the authority for what to build; this file
> keeps the *why* behind those choices, removed from the spec at `0101bf0` so the spec reads as
> requirements and an interface. Nothing here is a requirement. Where it disagrees with `spec.md`,
> `spec.md` wins.
>
> It stays in the work directory deliberately: the provider-API mappings below are useful to whoever
> writes `tau-providers`, `tau-storage`, or an adapter, and they are not durable subsystem contracts.
>
> Source: `git show 6051c5c:.agents/work/3-tau-core-minimal/spec.md`

## Design table with the `Why` column

The spec's table lost that column entirely. Rows and decisions are unchanged.

## Design table, as it stood (the `Why` column is what the spec dropped)

| Decision | Proposal | Why |
| --- | --- | --- |
| async vs sync | **Async traits, through `async_trait`.** `Provider` and `Tool::call` are `async`; `prompt` returns a `BoxStream`. | Two reasons, both measured. `Stream` is the shape that composes, which is what a consumer running several turns concurrently needs. And an AFIT (`-> impl Future`) trait is **not** `dyn` compatible — `error[E0038]` for `Box<dyn Provider>`, `Vec<Box<dyn Provider>>`, and `Vec<Box<dyn Provider + 'static>>` alike — so a provider chosen at runtime needs the boxed futures `async_trait` emits. Acceptance tests stay plain `#[test]` driving futures with `futures::executor::block_on`. |
| dependencies | **`thiserror`, `serde_json`, `futures-core`, `futures-util`, `async-stream`, `async-trait`.** | The first two remove code rather than add it: the `Display`/`Error` impls `CoreError` needs are otherwise hand-written, and every provider hands us parsed JSON, so a `String` there means each adapter reparses the same bytes. `futures-core` supplies `Stream`/`BoxStream`, `futures-util` (`default-features = false`) supplies `StreamExt::next`, `async-stream` writes the turn loop as a generator, and `async-trait` is the `dyn` shim above. The surface block compiles with `thiserror`, `serde_json`, `futures-core`, and `async-trait` only; `futures-util` and `async-stream` first get exercised by the turn loop under `unimplemented!()`, so they are chosen here and verified at `impl`, not by the gate below. |
| crates | **`crates/tau-core` is the core.** The root `tau` package stays the workspace anchor and the acceptance harness (`tests/acceptance/`), depending on `tau-core` as a `dev-dependency`. | Issue #3 names `tau-core`, and the root manifest already says members land under `crates/`. Versions are shared through `[workspace.dependencies]` so the harness's `json!` literals are the same `serde_json::Value` core's fields take. The harness declares its own `serde_json` and `futures` dev-dependencies rather than reaching through core: core re-exports `Value`, `BoxStream`, and `async_trait` because a `Provider` impl's own signature names them, and deliberately does not re-export `block_on` — that is a harness tool, and a harness that picked it up through core would keep compiling when the dependency it really relies on was gone. `futures` needs `default-features = false, features = ["std", "executor"]`: bare `default-features = false` has no `futures::executor`, and `executor` is what brings `block_on`, while `StreamExt::next` and `stream::select_all` sit under `std` alone. Verified by compilation in a scratch crate outside this tree, since no repo target compiles against this surface until the impl stage: that pair builds `block_on`, `StreamExt::next`, `stream::select_all` and `future::join_all`. What it does not give is the `join!` and `select!` macros, which need `async-await`, so an `_R3` author who reaches for `futures::join!` adds that feature and says so in the dependency comment. |
| `tau-storage`, `tau-providers` | **Deferred** to the issues that add a real backend or a real provider. Core ships `MemoryStore` only. | A crate with one trait and no implementation is a directory, not a subsystem. |
| loop-call limit | `Agent::config.max_calls`, named at construction; exceeding it errors. | A runaway loop must stop by default. The number is configuration, so core never supplies one implicitly; `DEFAULT_MAX_CALLS` is the value we suggest callers pass, and `tau-config` owns where it comes from once that crate exists. `Config` is the seam for every turn-scoped knob and reloads at turn boundaries, meaning the turn's first poll (R24); `tool_retries` is deliberately NOT in it — retry is a per-`Tool` property, since a tool that already ran its side effect must never be re-run, so that knob belongs on `Tool` in the issue that ships one, not on the agent. |
| streaming | **Pull.** `Provider::complete` resolves to a stream of `ProviderEvent`, and `prompt` returns a `BoxStream` of `Event` ending in `Answer` or exactly one `Err` (R19). | `Stream` is the shape that composes and that a consumer can move between threads (R22); a callback has no such combinator. The cost is that pull hands the consumer the turn's progress (R21): a turn nobody reads makes no progress. |
| message content | **`Vec<ContentBlock>`**, not `String`. | All three providers accept non-text parts in a user message today (Chat Completions `image_url`/`input_audio`/`file`; Responses `input_image`/`input_file`; Anthropic image and document blocks), and an assistant round interleaves text, reasoning, and calls in the order the model produced them. A `String` cannot hold either, and every requirement would have to break to add it later. |
| reasoning | **A `ContentBlock` variant with an opaque signature core never interprets.** | This is not provider-internal, which was my earlier position and is wrong. Anthropic `thinking` blocks carry a `signature` that must be "pass[ed] back unchanged in multi-turn and tool-use conversations"; altering or dropping it is a 400 `invalid_request_error`. Responses `reasoning` items carry `id` and `encrypted_content`, needed for stateless multi-turn continuity. Core's job is to move those bytes untouched: append what the provider reported, replay what was stored. Core does not reconcile the conventions — it carries an opaque `signature` on the block a provider reported it on, and each adapter maps its own field to and from that. So `signature` lives on `Reasoning` and nowhere else: Anthropic's `thinking.signature` and Responses' `encrypted_content` both describe reasoning, and Gemini's `thoughtSignature` belongs on the function-call part, which is `ToolCall`, not on `Text`. No per-call payload field is given now, because the two that must survive untouched are both reasoning; adding one to `ToolCall` later is *not* additive for callers that build one with a struct literal, since it is a plain constructible struct — that is the cost paid for R3's fakes being able to emit a call, and no consumer is supported this issue. |
| round assembly | **The provider reports the finished round.** The provider stream's terminal item is `ProviderEvent::Completed`, carrying the assistant `Message` to record, whose `stop` is why the round ended — one field, so a provider cannot report a stop that disagrees with its own message. | Providers already do this — Anthropic sends `message_delta` with `stop_reason`, Responses sends `output_item.done` with the whole item, and the signature above arrives there and nowhere else. So core does not guess a message by concatenating deltas it forwarded; it stores what the provider said it produced. Deltas stay the display path. `pi` is the same: the partial in context is replaced by the final message at `done`. |
| stop reasons | **One `StopReason` enum, `#[non_exhaustive]`, with an `Other(String)` catch-all.** | Lossless mapping is impossible, so the shape admits it: Chat Completions has `stop`/`length`/`tool_calls`/`content_filter`; Responses has no finish reason at all, only `status` plus `incomplete_details.reason` (`max_output_tokens`/`max_messages`/`content_filter`/`steered`); Anthropic has `end_turn`/`max_tokens`/`stop_sequence`/`tool_use`/`pause_turn`/`refusal`/`model_context_window_exceeded`. `pause_turn`, `model_context_window_exceeded`, `max_messages` and `steered` have no counterpart, and Anthropic's `refusal` is not `content_filter`. A forced five-value mapping would silently rewrite all four. |
| truncation | **A `Length` round's tool calls are failed, not executed.** | `pi`'s rule, and the reason is in its comment: a cut-off answer may leave every call in it carrying truncated arguments, so running them risks damage the model never asked for. This is why `StopReason` is on the recorded message and not only on the consumer's stream. |
| partial answers | **A round whose provider stream failed mid-way keeps what arrived**, recorded as an assistant message with `stop = Error`. | `pi` pushes the message unconditionally and only then inspects `stopReason` (`agent-loop.js:147-157`), so an aborted or errored partial with its streamed text enters the transcript. Throwing away model output that a later turn could recover from is the worse default. |
| append unit | **One append per completed message.** Never one per delta. | `pi` persists on `message_end` only. Deltas are display; the store holds messages. |
| tool dispatch | **Parallel by default, results in the model's call order.** | `pi`'s default (`agent-loop.js:414-464`): every call in a round starts, they run concurrently, and the results are then returned in the order the model asked for them, not the order they finished. A separate probe on this toolchain showed `join_all` over `Arc<dyn Tool>` futures overlapping while staying inside one task — run outside both compile gates, so it evidences that the shape is achievable, not that the surface block builds. It holds alongside R22 (core never spawns). `ProviderEvent::ToolCall` reaches core with its arguments whole, and core dispatches only once the round's stream reports `Completed`, emitting `Event::ToolCall` at that point. |
| tool failure | Fed back to the provider as that call's result. | The model can recover; aborting a turn over one bad call wastes the work already done. |

## Prose the cut removed, in document order

Verbatim. Re-worded sentences appear as their pre-cut form, so read them against
`spec.md` for context.

provider APIs (OpenAI Chat Completions, OpenAI Responses, Anthropic Messages). `pi` is the reference
for *behaviour* — when a message is recorded, what happens to a partial answer, in what order tool
results are returned — and never for implementation. Where the providers disagree, the shape here is
the one that loses the least information, and the losses are named.
may not. `conventions-acceptance` asks for one requirement per behaviour, and R3, R19 and R22 each
pin several observables under one heading. That is a deliberate waiver, not an oversight: once a test
names an id it never renumbers, so splitting one observable out would strand it under an id far from
the behaviour it completes. Ids did move before any test referenced one — withdrawing a heading in
`6cc93fc` pulled R23–R25 down a place — and that was free only because nothing pointed at them yet.
The harness matches tests on the id, so those three are expected to yield several `#[test]`
functions rather than one asserting everything at once.
because `Agent` must be shareable to be `prompt`ed through an `Arc` (R22). `tools` holds
`Arc<dyn Tool>`; R26 pins what that is for.
A field a role does not use is empty: an empty `Vec` or `None`. Core
does not reject nonsense combinations (a `Role::User` carrying a `ContentBlock::ToolCall`); an
adapter that cannot map one says so in its own error.
`Reasoning::signature` is `Option<String>` and opaque because the payloads are base64 strings on the wire
(Anthropic `signature`, Responses `encrypted_content`) and core must return them bit-identical
(R23), not because core can validate them — it cannot.
`args` and `parameters` are `Value` because a provider has already parsed them by the time core
sees them; core never parses or validates JSON, so malformed tool arguments are the provider
implementation's error to report, not a case any requirement here tests.
gets one `Role::Tool` result whose content is exactly `truncated answer: tool call not executed`, so
the model can see the calls were rejected rather than performed. That text wins over R7's: a `Length`
round naming a tool that is not registered carries `truncated answer: tool call not executed`, because
the name was never looked up — execution, and so lookup, is what truncation skips.
`Event::ToolCall` and `Event::ToolResult` are still emitted per call (R19). The round still asked for calls, so R5's stop
condition does not fire and the loop re-asks.
This heading pins several observables — name matching, the concurrency witness, append order, the
`Length` rejection, duplicate ids — and is covered by several `_R3` tests rather than one, per the
waiver named under Public surface.
Reading a session id that was never appended to returns an empty list and is not an error. The reason is
a contract on `SessionStore` — the first prompt on a session is always an id the store has not seen,
and an error there would make first use impossible — but the only implementation in scope is
`MemoryStore`, and this test asserts it through that implementation: its `messages` for an unseen id
returns an empty `Vec`. A later backend inherits the obligation without inheriting this test.
There is no `create`. A session exists once a message is appended to it, and a `create` would have
nothing to record: core's `SessionStore` has no session metadata — no identity beyond the id string,
no parent link, nothing to write down. That is what makes a create call worthless at this layer,
which is why one belongs to issue #6 rather than here.
Both are compile facts about named items in the API, and those are decidable. That is the whole claim:
the fixture decides *these two names*. It cannot decide the wider promise that core invents no
budget-free way to build an agent at all — a hypothetical `Agent::with_defaults(provider, store)` would
defeat that promise and leave every fixture below in its expected state. The wider promise is therefore
a constraint on the implementation, checked at `impl` review, not an observable.
That equality is a property of an append-log store, not of `SessionStore`: a store holding a
compaction or a summary has a replay set that is a *derived view* of what it holds, and core reading
through `messages` would either send the summary's contents as if they were turns or send the whole
log and defeat the compaction. R5's `CompletionRequest.messages == store.messages(session)` is the
same assumption stated for the middle of a turn. Both are issue #6's to settle, where the store grows
the metadata and the second read path that make a derived view representable; here they hold only for
a store with no summaries.
This heading pins several observables — the delta order, `ToolCall`/`ToolResult` pairing, terminal
`Answer` or one `Err`, the stored-`stop` exception above — and is covered by several `_R19` tests
rather than one, per the waiver named under Public surface.
Persisting that partial can itself fail, and then the store owns the outcome: appending it failing ends
the turn with `Err(CoreError::Storage)`, not `Provider`, and with no further provider call (R15) — a
round that failed for provider reasons and then could not write its partial reports the write. The
partial is recorded, not thrown away: one `Role::Assistant` message is appended whose content is
`ContentBlock::ToolCall` — a replayed call with no matching `Role::Tool` result is a request every
provider rejects, and dispatch waited for a round that never completed — and no reasoning block, since
persisting one needs the signature only a completed round reports (R23). Deltas already forwarded to
the consumer are not re-emitted, and this is one message, not one per delta (R2).
`Err` records no tool result, and none of its calls appear as `Event::ToolCall` (R19), because
dispatch waits for the round to report `Completed`, per the tool-arguments decision above.
The two units are distinct and both are asserted. Persistence happens once per completed message, so
a dropped round is not recorded half-written; and a round that was cut short by *core being dropped*
records nothing, because a dropped stream runs no code to append with. That is the asymmetry with
R20, and it belongs to pull plus no-spawn: a provider stream that fails while core is still driving
it leaves a partial message (R20), and one the consumer abandoned leaves nothing. A consumer that
wants an abandoned turn recorded has to finish reading it.
A round's concurrent tool dispatch (R3) is the same task polling several futures, not a task per
tool, so it does not contradict this.
This heading pins two observables — thread identity across a whole turn, and the `Send + 'static`
bound on the returned stream — and is covered by several `_R22` tests rather than one, per the
waiver named under Public surface.
back byte-identical, because core neither rewrites nor drops them. This is the contract Anthropic
enforces with a 400 on an altered thinking signature and Responses relies on for stateless
multi-turn continuity; core cannot recompute either, so it must not touch them.
the snapshot is taken on the first poll and not inside `prompt` — `prompt` is a generator whose body
does not run until it is polled. So a test that wants a turn to start under the old limit reloads
This is what `tools: Vec<Arc<dyn Tool>>` is for, and it is the only requirement that constrains that
field. `prompt` returns a `BoxStream<'static, _>`, so a round's futures must own their tool rather
than borrow it, and one `Box<dyn Tool>` can be moved into one future — a second call to the same
registration has nothing left to own. Measured on this toolchain that a *single* call's future is
`'static` under `Box` exactly as under `Arc`, so `'static`-ness is not the axis and cloneable ownership
is. A dispatcher that resolves names to an index and runs one future per registration would answer the
second call with the first's result, or not at all.
Cancellation beyond drop (a cancel handle a consumer can invoke while holding the stream), which
would also be the only way to record an *aborted* partial and so needs a `StopReason::Aborted` this
issue has no way to set;
wall-clock deadlines (bounding one needs an injected clock, so `max_calls` is the only guard this
issue ships), retry and backoff — including any `tool_retries`, which is a per-`Tool` property (a
non-idempotent tool must never be re-run) and so belongs on `Tool`, not in the turn-wide `Config`;
streaming tool-call *argument* deltas, token counting and `Usage`,
subagents,
MCP, image and document content parts (the `ContentBlock` enum is `#[non_exhaustive]` so these are
additive, and no requirement here produces one), non-text tool results (a tool returns text; letting
one return image blocks widens `Tool::call` and is the issue that ships a real tool), per-tool
sequential dispatch (a `Tool` opt-out of concurrent execution for tools that mutate shared state;
`pi` has it, and `tau-tools` does not exist yet), on-disk storage formats, provider implementations,
system-prompt
management, configuration loading (`tau-config`, which does not exist yet), compaction and any other
derived replay view (issue #6), and any crate other than
`tau-core`.
`store` is `Mutex<S>` rather than `&mut self` because a streaming `prompt` takes the agent by shared
reference, and the store lock is never held across an `await` — a guard that outlives one makes the
turn's future not `Send`. `prompt` copies the `Config` out of its `RwLock` for the same reason:
a read guard held for a turn's life would span `complete().await` and break R22's `Send` bound.
Neither lock is poisoned into a turn: `prompt` recovers the inner value from a poisoned `RwLock` read or
a poisoned store `Mutex`, via `PoisonError::into_inner`. That is safe here because every store call is
short — taken and released inside one `await`-free span — and the alternative, surfacing it as
`CoreError::Storage`, would turn an unrelated panic
elsewhere into a turn that stops yielding `Answer` or one `Err` (R19) with no fault in the turn.
Nothing here claims more than that: `prompt` calls are serialised only to the extent of each
individual store operation, and running two turns on one `Agent` concurrently is not
a requirement of this issue.
