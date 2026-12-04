# Spec: Tau core (minimal)

Issue #3 adds the `tau-core` crate: the message model, the provider and tool
interfaces, the session-store interface, and the turn loop that drives them. Nothing talks to a
real model or a real database here — that is what the adapter crates are for, and none exist yet.

Everything below is testable without a network: the acceptance tests implement `Provider`, `Tool` and
`SessionStore` in-process, assert on what each receives and returns, and drive every turn with
`futures::executor::block_on` — the harness needs no task runtime, because core never spawns.

## Proposed shape

| Decision | Proposal | Why |
| --- | --- | --- |
| async vs sync | **Async traits.** `Provider` and the turn are `async`; `Agent` stays generic, so an AFIT return type needs no `dyn` shim. | Fan-in (R22) needs a `Stream`, and `Stream` only composes (`select_all`); a callback has no equivalent. Core never spawns (R23), so no executor is chosen here. Acceptance tests stay plain `#[test]` driving futures with `futures::executor::block_on` — no task runtime in the harness. |
| dependencies | **`thiserror`, `serde_json`, `futures-core`, `futures-util`, `async-stream`.** `CoreError` derives `Error`; tool arguments and parameter schemas are `serde_json::Value`. | The first two remove code rather than add it: the `Display`/`Error` impls `CoreError` needs are otherwise hand-written, and every provider hands us parsed JSON, so a `String` here means each adapter reparses the same bytes. `futures-core` supplies `Stream`/`BoxStream`, `futures-util` (`default-features = false`) supplies `StreamExt::next`, and `async-stream` writes the turn loop as a generator instead of a hand-rolled state machine over `poll_fn`. Lockfile cost, measured in a scratch crate on this toolchain: 13 entries on the two-dep baseline, 20 with these three, so 7 more — `futures-core`, `futures-util`, `futures-task`, `pin-project-lite`, `async-stream`, `async-stream-impl`, and a second `syn` major alongside `thiserror-impl`'s, since `async-stream-impl` wants 2.x. |
| crates | **`crates/tau-core` is the core.** The root `tau` package stays the workspace anchor and the acceptance harness (`tests/acceptance/`), depending on `tau-core` as a `dev-dependency`. | Issue #3 names `tau-core`, and the root manifest already says members land under `crates/`. The harness shares `serde_json` and `futures` with core through `[workspace.dependencies]`, so its `json!` literals are the same type core's fields take and its `block_on` and `select_all` are the same futures the surface names; see the `Value` and `BoxStream` re-exports below. `futures` needs `default-features = false, features = ["std", "executor", "async-await"]` — bare `default-features = false` has neither `futures::executor` nor `futures::stream::select_all` — and that set costs the same lockfile as default features. |
| `tau-storage`, `tau-providers` | **Deferred** to the issues that add a real backend or a real provider. Core ships `MemoryStore` only. | A crate with one trait and no implementation is a directory, not a subsystem. |
| loop-call limit | `Agent::max_calls`, defaulting to `DEFAULT_MAX_CALLS` = **8**; exceeding it errors. | A runaway loop must stop by default. The number is configuration, so core only takes it as a parameter; `tau-config` owns where it comes from once that crate exists. |
| streaming | **Pull.** `Provider::complete` resolves to a stream of `ProviderEvent`, and `prompt` returns a `BoxStream` of `Event` whose last item is `Answer`. | A consumer merging several turns needs `Stream`, which composes through `select_all`; a callback has no such combinator, and fan-in from several providers into one consumer is a stated need. The cost is that pull hands the consumer the turn's progress (R21): a turn nobody reads makes no progress, and one abandoned before its first poll records nothing. |
| tool arguments while streaming | **Assembled before dispatch.** `ProviderEvent::ToolCall` reaches core with its arguments whole, and core dispatches only once the round's stream ends cleanly, emitting `Event::ToolCall` at that point. | Core cannot invoke a tool whose arguments it has not seen whole. Waiting for the round also means a round that fails midway never showed the consumer a call whose result could not arrive (R19, R20). Streaming argument *deltas* is a display concern for a later issue. |
| tool failure | Fed back to the provider as that call's result. | The model can recover; aborting a turn over one bad call wastes the work already done. |

## Public surface

The shape the requirements below are asserted through. Names may change; the observable behaviour
may not.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role { System, User, Assistant, Tool }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall { pub id: String, pub name: String, pub args: serde_json::Value }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
    pub tool_calls: Vec<ToolCall>,     // used by Role::Assistant
    pub tool_call_id: Option<String>,  // used by Role::Tool: the call this answers
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec { pub name: String, pub description: String, pub parameters: serde_json::Value }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionRequest { pub messages: Vec<Message>, pub tools: Vec<ToolSpec> }
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

// What one provider round trip streams to core. Args are whole: dispatch waits for them.
#[derive(Debug, Clone, PartialEq)]
pub enum ProviderEvent { Text(String), ToolCall(ToolCall) }

// What a turn streams to its consumer. The last item on a successful turn is Answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Text(String),                        // assistant text delta, forwarded as received
    ToolCall(ToolCall),                  // emitted at dispatch, so its arguments are complete
    ToolResult { id: String, content: String }, // what core sent back for that call
    Answer(String),                      // assembled final text, terminal, emitted after its append
}

pub trait Provider {
    fn complete(&self, req: &CompletionRequest)
        -> impl Future<Output = Result<BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError>> + Send;
}

pub trait Tool {
    fn spec(&self) -> ToolSpec;
    fn call(&self, args: &serde_json::Value) -> Result<String, BoxError>; // Err text goes back to the model
}

pub trait SessionStore {
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError>;
    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError>;
}

pub struct MemoryStore; // SessionStore, in-process

pub const DEFAULT_MAX_CALLS: u32 = 8; // tau-config supplies this value once it exists

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("provider: {0}")]
    Provider(#[source] BoxError),
    #[error("session store: {0}")]
    Storage(#[source] BoxError),
    #[error("provider call limit reached after {calls} calls")]
    LimitReached { calls: u32 },
}
// `source()` is the wrapped error, None for LimitReached, so a test can assert on the text of a
// carried error.

pub use serde_json::Value;                  // the harness names this, never the `serde_json` crate
pub use futures_core::stream::BoxStream;    // an impl of Provider names this in its signature

pub struct Agent<P: Provider, S: SessionStore> {
    pub provider: P,
    pub store: std::sync::Mutex<S>,               // interior-mutable: prompt streams, so it takes &self
    pub tools: Vec<Box<dyn Tool + Send + Sync>>,
    pub max_calls: u32,
}

impl<P: Provider, S: SessionStore> Agent<P, S> {
    /// Defaults applied; a caller overrides `tools` and `max_calls` by field.
    pub fn new(provider: P, store: S) -> Self {
        Self { provider, store: std::sync::Mutex::new(store), tools: Vec::new(), max_calls: DEFAULT_MAX_CALLS }
    }
}

impl<P: Provider + Send + Sync + 'static, S: SessionStore + Send + 'static> Agent<P, S> {
    /// One user turn, as a stream: no work until first polled, ends with `Answer` or one `Err`.
    pub fn prompt(self: &std::sync::Arc<Self>, session: &str, text: &str)
        -> BoxStream<'static, Result<Event, CoreError>>;
}
```

A field a role does not use is empty: `String::new()` for `content`, an empty `Vec` or `None`. Core
does not reject nonsense combinations (a `Role::User` carrying `tool_calls`); an adapter that cannot
map one says so in its own error.

`args` and `parameters` are `Value` because a provider has already parsed them by the time core
sees them; core never parses or validates JSON, so malformed tool arguments are the provider
implementation's error to report, not a case any requirement here tests.

## Requirements

### R1: A provider answer with no tool calls ends the turn

Verify: test

Draining the stream for that turn yields the `Event::Text` deltas the provider emitted, in order,
followed by `Event::Answer` carrying their concatenation, which is always the stream's last item
and may be empty. The provider is asked exactly once and no registered tool is invoked. When
`Answer` arrives, `messages` for the session already holds that assistant message: core appends
before emitting, so a consumer that reads the store on seeing `Answer` never races the loop.

### R2: The session records every message the turn produces, in order

Verify: test

Against `Agent` configured with `MemoryStore`, the transcript for the session, in append order,
is: the user prompt; then, for each provider round trip whose answer carried calls, that
assistant message followed by one `Role::Tool` result per call in call order; then the answering
assistant message, once, last. A turn that used no tools records exactly two messages.

A round's assistant message is appended when that round's provider stream ends without error, and
its tool results follow as each call is dispatched — so nothing of a round is recorded until the
round is over, and what is recorded is never rolled back. The user prompt is appended before the
first budget check, which is why a turn ended by `LimitReached` still records it (R9), and why the
only turn that records nothing at all is one abandoned before its first poll (R21).

After the stream ends — with `Answer`, or with `Provider`, `Storage`, or `LimitReached` — `messages`
holds exactly what was appended up to that point. The exception is a failed append itself: a user
prompt that could not be written leaves the transcript empty. R20 and R21 are the two ways a turn
ends before reaching its appends.

Deltas are not messages: a streamed answer is stored once, as the assembled `Message`, never one row
per `Event::Text`.

### R3: Each tool call in an answer is dispatched to the registered tool

Verify: test

Calls in one answer are dispatched sequentially, in call order, by exact string equality between
`ToolCall.name` and `Tool::spec().name`, first registered match wins; the tool receives the call's
`args` value, once. The `Role::Tool` results are appended in that same order before the
next provider call. Core does not deduplicate ids: two calls sharing an id yield two results
carrying it.

### R4: A tool result answers the call it came from

Verify: test

The result is a `Role::Tool` message whose `tool_call_id` is the id the provider put on the call,
and whose `content` is what the tool returned.

### R5: The loop re-asks the provider until an answer has no tool calls

Verify: test

A provider that asks for a tool once, then answers, takes two provider calls and both requests are
observed by the provider. `CompletionRequest.messages` is exactly `store.messages(session)` at that
moment — nothing added, nothing dropped.

### R6: The provider sees every registered tool

Verify: test

Each request's `tools` carries the `ToolSpec` of every tool registered on the agent, in
registration order. Duplicate names are not deduplicated, so the two fakes must differ in some field
other than `name` for that to be observable.

### R7: A call naming no registered tool is answered with an error

Verify: test

No registered tool is invoked for the name, and the provider receives a `Role::Tool` result for
that call id whose content is exactly `no such tool: <name>`.

### R8: A failing tool is answered with its error text

Verify: test

`Tool::call` returning `Err` produces a `Role::Tool` result whose content is the error's `Display`
text.

### R9: The turn stops at the provider-call limit

Verify: test

With `max_calls` set to *n* against a provider that always asks for a tool, the stream ends with
`Err(CoreError::LimitReached { calls: n })` and exactly *n* requests reach the provider; the
*n* + 1-th is never attempted. The budget counts every call to `Provider::complete`, including the
final answering call, and `calls` is the configured limit. The limit is checked before
`Provider::complete`, not before dispatch, so the round that exhausts the budget still dispatches
its tool calls and records them. With `max_calls = 1`, a provider that answers without tool calls
on its first response succeeds; with `max_calls = 0` no request reaches the provider, the stream
ends with `LimitReached { calls: 0 }`, and the user prompt is still recorded (R2).

### R10: A provider failure ends the turn

Verify: test

`Provider::complete` itself returning `Err` makes the stream yield one
`Err(CoreError::Provider)` whose `source()`, `Display`-ed, equals the error text the provider
returned, and end; no further provider call is made.

### R11: An unknown session has no messages

Verify: test

`MemoryStore::messages` for a session id that was never appended to returns an empty list and is
not an error.

### R12: Sessions in one store are isolated

Verify: test

`MemoryStore` appended to under session `a` and session `b` gives each session `messages`
containing only its own, in its own order.

### R13: An agent with no tools sends an empty tool list

Verify: test

Each request's `tools` is an empty list.

### R14: A tool-call failure does not end the turn

Verify: test

Whether the call named no tool (R7) or the tool failed (R8), the turn continues: the provider is
asked again and the stream reaches `Answer` rather than ending in an error.

### R15: A session-store failure surfaces as a storage error

Verify: test

A `SessionStore` whose `append` or `messages` returns `Err` makes the stream yield one
`Err(CoreError::Storage)` whose `source()`, `Display`-ed, equals that error text, and end. No
provider call follows a failed user-prompt append, and nothing already recorded is removed: a
failure on any assistant append — a round's or the answering one, which then emits no
`Event::Answer` (R1) — leaves the prompt and earlier rounds, and a failure on a tool result's
append leaves that round's assistant message too.

### R16: The default provider-call budget is 8

Verify: test

`DEFAULT_MAX_CALLS` is 8, an `Agent` built by `new` carries it, and a turn needing two provider
calls succeeds against that default.

### R17: The loop never synthesises a `Role::System` message

Verify: test

Nothing core appends writes `Role::System`: a turn that uses tools leaves every recorded message
`User`, `Assistant`, or `Tool`. System-prompt management belongs to a later issue.

### R18: A second turn on a session replays the stored history

Verify: test

After one `prompt` on a session, a second `prompt` on the same session sends a first request equal
to the transcript the first turn left — both user messages in order, then the new prompt — so the
provider sees the whole conversation.

### R19: A turn is a stream that ends once, with `Answer` or one error

Verify: test

For a stream drained to its end: the stream ends either with `Event::Answer` or with exactly one
`Err`, never both and nothing after the end; every `ProviderEvent::Text` the provider emitted
appears in order as an `Event::Text` with its text unchanged; and `Event::Answer` carries the
concatenation of the deltas of the answering round. Every call that reaches the dispatch step,
including one naming no registered tool, appears as `Event::ToolCall` with its arguments already
complete, followed by the `Event::ToolResult` carrying that call's id and R7's text for an unknown
name. A turn that ends in `Err` ends at that `Err`: a round that failed dispatched nothing, so
its calls produced no `ToolCall` event at all (R20), and the only way a `ToolCall` reaches a consumer
without its `ToolResult` following is a `Storage` failure on that result's append (R15).

### R20: A provider stream failing mid-turn ends the turn and records nothing for that round

Verify: test

A `ProviderEvent` stream yielding `Err` after some deltas makes the stream yield one
`Err(CoreError::Provider)` and end. Deltas already forwarded are not stored, and no message from
that round — assistant or tool — is appended, so `messages` still ends at the last completed round.
A round that yielded `ProviderEvent::ToolCall` before its `Err` records no message for that round
either, and none of its calls appear as `Event::ToolCall` (R19), because dispatch waits for the
round to end cleanly (R2).

### R21: A turn makes no progress until it is read, and stops when abandoned

Verify: test

`prompt` does no work until the returned stream is first polled, so dropping a stream that was never
polled appends nothing at all — not even the user prompt. Dropping it after some items stops the
provider: the provider stream it was holding is dropped (witnessed by a guard it owns) and its poll
count stops growing, and nothing that had not already been appended is appended. Abandoning
mid-turn therefore keeps the prompt and any completed rounds (R2); only the never-polled case
records nothing.

### R22: Several turns merge into one consumer stream

Verify: test

Two `Agent`s of different provider types, each `prompt`ed, can be merged by the consumer into one
stream through `futures::stream::select_all`, and every item of both turns arrives. `prompt` already
returns `BoxStream`, so no boxing or pinning is needed to build the vector; heterogeneous provider
types erase to the same stream type. Each turn's own items arrive in that turn's order; interleaving
between turns is unspecified, so a test asserts per-turn order and the total, not a merged sequence.
Neither `Event` nor `CoreError` carries a session id — `select_all` cannot report which input an item
came from — so the consumer tags each stream's items itself, for example `stream.map(|e| (session, e))`,
before merging.

### R23: Core never spawns

Verify: test

Core never spawns a task, which is what makes the following two observable properties hold: driving a
turn with `futures::executor::block_on` runs the provider's `complete` and every poll of its stream on
the calling thread — the `ThreadId` seen inside the provider equals the one in the test, for the whole
turn — and the stream `prompt` returns is `Send + 'static`, checked at compile time by a helper
generic over `S: Stream + Send + 'static`, so a consumer can move it to another thread or hand it to a
task runtime core has never heard of.

## Out of scope

Cancellation beyond drop (a cancel handle a consumer can invoke while holding the stream),
wall-clock deadlines (bounding one needs an injected clock, so `max_calls` is the only guard this
issue ships), retry and backoff, streaming tool-call *argument* deltas, token counting, subagents,
MCP, parallel tool execution, on-disk storage formats, provider implementations, system-prompt
management, configuration loading (`tau-config`, which does not exist yet), and any crate other than
`tau-core`.

`store` is `Mutex<S>` rather than `&mut self` because a streaming `prompt` takes the agent by shared
reference, and the lock is never held across an `await` — a guard that outlives one makes the turn's
future not `Send`. Nothing here claims more than that: `prompt` calls are serialised only to the
extent of each individual store operation, and running two turns on one `Agent` concurrently is not
a requirement of this issue.
