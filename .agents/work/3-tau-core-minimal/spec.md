# Spec: Tau core (minimal)

Issue #3 adds the `tau-core` crate: the message model, the provider and tool
interfaces, the session-store interface, and the turn loop that drives them. Nothing talks to a
real model or a real database here — that is what the adapter crates are for, and none exist yet.

Everything below is testable without a network: the acceptance tests implement `Provider`, `Tool` and
`SessionStore` in-process, assert on what each receives and returns, and drive every turn with
`futures::executor::block_on` — the harness needs no task runtime, because core never spawns.

Behaviour is modelled on `pi` (`@earendil-works/pi-agent-core`, `@earendil-works/pi-ai`) and on the
provider APIs (OpenAI Chat Completions, OpenAI Responses, Anthropic Messages). `pi` is the reference
for *behaviour* — when a message is recorded, what happens to a partial answer, in what order tool
results are returned — and never for implementation. Where the providers disagree, the shape here is
the one that loses the least information, and the losses are named.

## Proposed shape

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

## Public surface

The shape the requirements below are asserted through. Names may change; the observable behaviour
may not. `conventions-acceptance` asks for one requirement per behaviour, and R3, R19 and R22 each
pin several observables under one heading. That is a deliberate waiver, not an oversight: once a test
names an id it never renumbers, so splitting one observable out would strand it under an id far from
the behaviour it completes. Ids did move before any test referenced one — withdrawing a heading in
`6cc93fc` pulled R23–R25 down a place — and that was free only because nothing pointed at them yet.
The harness matches tests on the id, so those three are expected to yield several `#[test]`
functions rather than one asserting everything at once.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role { System, Developer, User, Assistant, Tool }

// Chat Completions takes `developer` and `system` as input roles, and `developer` supersedes
// `system` for o1-and-newer models; Responses keeps both as `EasyInputMessage` roles alongside
// top-level `instructions`; Anthropic takes only `user`/`assistant` and moves standing rules to a
// top-level `system`. So core names both and each adapter maps down (or across, for Anthropic).
// Core synthesises neither (R17).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall { pub id: String, pub name: String, pub args: serde_json::Value }

/// One part of a message. `#[non_exhaustive]` so image and document parts — which every provider
/// accepts and no requirement here produces — are an additive change, not a breaking one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContentBlock {
    Text(String),
    /// Reasoning. `text` is what a consumer may display, which for Responses is a *summary* and
    /// for Anthropic with the default `display` is empty; `signature` is the opaque payload the
    /// provider requires back (Anthropic `signature`, Responses `encrypted_content`/item `id`) and
    /// core never parses. `redacted` marks a payload the provider filtered.
    Reasoning { text: String, signature: Option<String>, redacted: bool },
    ToolCall(ToolCall),
}

/// Why a round or a turn ended. `#[non_exhaustive]` with `Other` because the providers' sets do not
/// map onto each other; the exact string the provider reported is kept rather than approximated.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StopReason {
    EndTurn,
    ToolUse,
    /// Cut off by an output limit: its tool calls are not executed (R3).
    Length,
    /// A round that ended in failure, with no answer reported: the stream yielded `Err`, or it
    /// ended without a `Completed` (R20). The only failure variant core sets itself.
    Error,
    /// Anything a provider reports that has no variant here, verbatim.
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
    pub tool_call_id: Option<String>, // used by Role::Tool: the call this answers
    pub stop: Option<StopReason>,     // Role::Assistant only: why that round ended
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec { pub name: String, pub description: String, pub parameters: serde_json::Value }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionRequest { pub messages: Vec<Message>, pub tools: Vec<ToolSpec> }

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

// What one provider round trip streams to core. Args are whole: dispatch waits for them.
// `Completed` ends a successful round; core stops polling there (R19).
#[derive(Debug, Clone, PartialEq)]
pub enum ProviderEvent {
    Text(String),
    Thinking(String),
    ToolCall(ToolCall),
    Completed { message: Message },           // the round to record; its ToolCall blocks, not its
                                                 // stop, decide whether the loop continues (R5)
}

// What a turn streams to its consumer. The last item on a successful turn is Answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Text(String),                        // assistant text delta, forwarded as received
    Thinking(String),                    // reasoning delta, forwarded as received
    ToolCall(ToolCall),                  // emitted at dispatch, so its arguments are complete
    ToolResult { id: String, content: String }, // what core sent back for that call
    Answer { text: String, stop: StopReason },  // the recorded message's Text blocks concatenated,
                                                 // and its stop, or EndTurn when it reported
                                                 // none; terminal, emitted after its append
}

#[async_trait::async_trait]
pub trait Provider: Send + Sync {
    /// A provider applies back-pressure: read the next SSE frame on demand, or
    /// bridge through a *bounded* channel. It must not buffer unbounded frames behind
    /// the stream — core is pull, so a slow consumer stalls the poll, not core's queue.
    async fn complete(&self, req: &CompletionRequest)
        -> Result<BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError>;
}

#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;
    async fn call(&self, args: &serde_json::Value) -> Result<String, BoxError>; // Err text goes back to the model
}

pub trait SessionStore {
    /// `Err` leaves the session exactly as it was: no message appended, none altered. Core relies on
    /// this — it has no rollback — so a result whose append failed is absent from `messages` and from
    /// the event stream alike (R19). A fake that pushes then returns `Err` breaks R19 for the wrong reason.
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError>;
    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError>;
}

#[derive(Debug, Default)]
pub struct MemoryStore { sessions: std::collections::HashMap<String, Vec<Message>> } // SessionStore, in-process
// Required, not incidental: `Agent::new` bounds `S: SessionStore`, so a test building
// construct an agent at all, and R11/R12/R13 assert through it. The same crate as the struct, so the
// private field is in scope.
impl SessionStore for MemoryStore {
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError> {
        self.sessions.entry(session.to_string()).or_default().push(message.clone());
        Ok(())
    }
    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError> {
        // R11: an unseen id is an empty transcript, not an error.
        Ok(self.sessions.get(session).cloned().unwrap_or_default())
    }
}

pub const DEFAULT_MAX_CALLS: u32 = 8; // a suggested value, not one core applies behind a caller's back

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
pub use async_trait::async_trait;           // ditto for the attribute on its `impl` blocks

/// Turn-scoped configuration, reloadable at turn boundaries (R24). `#[non_exhaustive]` with
/// a `new` that names the budget and NO `Default`, so no construction path supplies a budget
/// behind a caller's back (R16). Adding a field here is additive. `Clone` because `prompt` copies
/// the snapshot rather than holding a guard across an `await`.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Config { pub max_calls: u32 }
impl Config { pub fn new(max_calls: u32) -> Self { Self { max_calls } } }

pub struct Agent<P: Provider, S: SessionStore> {
    pub provider: P,
    pub store: std::sync::Mutex<S>,               // interior-mutable: prompt streams, so it takes &self
    pub tools: Vec<std::sync::Arc<dyn Tool>>,
    pub config: std::sync::RwLock<Config>,  // copied once, on the turn's first poll (R21, R24)
}

impl<P: Provider, S: SessionStore> Agent<P, S> {
    /// No default is applied: the caller names the budget, typically `Config::new(DEFAULT_MAX_CALLS)`.
    pub fn new(provider: P, store: S, config: Config) -> Self {
        Self { provider, store: std::sync::Mutex::new(store), tools: Vec::new(), config: std::sync::RwLock::new(config) }
    }

    /// Swap configuration. Takes effect on the next turn's first poll; a turn already polled keeps
    /// the snapshot taken on its first poll (R24).
    pub fn set_config(&self, config: Config) { *self.config.write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = config; }
}

// Bounds stronger than `new`'s on purpose: `prompt` returns a `BoxStream<'static, _>` that
// captures `Arc<Self>`, so `Self: 'static` (hence `P: 'static`), and R22 asserts that stream is
// `Send`. Construction and plain field access need neither, so `new` stays in the looser block.
impl<P: Provider + 'static, S: SessionStore + Send + 'static> Agent<P, S> {
    /// One user turn, as a stream:
    pub fn prompt(self: &std::sync::Arc<Self>, session: &str, text: &str)
        -> BoxStream<'static, Result<Event, CoreError>>;
}
```

`Provider: Send + Sync` and `Tool: Send + Sync` are on the traits, not spelled out at each field,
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

## Requirements

### R1: A provider answer with no tool calls ends the turn

Verify: test

Draining the stream for that turn yields the `ProviderEvent::Text` deltas the provider emitted, in
order, followed by `Event::Answer` carrying the text of the message the provider reported in
`Completed`, which is always the stream's last item. `Answer.text` is that message's
`ContentBlock::Text` blocks concatenated in order — never the deltas, which arrived separately as
`Event::Text` — so a message reporting no text blocks yields `Answer { text: String::new(), .. }`.
The provider is asked exactly
once and no registered tool is invoked. When `Answer` arrives, `messages` for the session already
holds that assistant message: core appends before emitting, so a consumer that reads the store on
seeing `Answer` never races the loop.

### R2: The session records every message the turn produces, in order

Verify: test

Against `Agent` configured with `MemoryStore`, the transcript for the session, in append order,
is: the user prompt; then, for each provider round trip whose answer carried calls, that
assistant message followed by one `Role::Tool` result per call in call order; then the answering
assistant message, once, last. A successful turn that used no tools (R1) records exactly two.

The unit of persistence is a completed message. Nothing is appended per delta: a streamed round is
recorded once, as the `Message` the provider reported in `Completed`, never one row per
`Event::Text` or `Event::Thinking`. Core records that message unchanged. A round whose stream failed
has no `Completed`, so core builds its one assistant message from what had arrived (R20).

The user prompt is appended before the first budget check, which is why a turn ended by
`LimitReached` still records it (R9). A transcript stays at its pre-turn contents — which is empty only for the first turn on an unseen
session — when the stream `prompt` returned is
dropped before its first poll (R21), when the user-prompt append fails (R15), or when the start-of-turn
`messages` read fails (R15); each is asserted where it is defined, and no requirement here claims that list is
exhaustive.

After the stream ends — with `Answer`, or with `Provider`, `Storage`, or `LimitReached` — `messages`
holds exactly what was appended up to that point. The exception is a failed append itself: a user
prompt that could not be written leaves the pre-turn transcript unchanged. R20 is the way a turn ends with
a partial still recorded, and R21 the way it ends with nothing recorded at all.

### R3: Each tool call in a round is dispatched, concurrently, with results in call order

Verify: test

Calls in one round are dispatched by exact string equality between `ToolCall.name` and
`Tool::spec().name`, first registered match wins; the tool receives the call's `args` value, once.
In a round of two or more calls, the calls are dispatched together, not one after another. The
witness is a fake pinned to this contract: it appends `start` the first time it is polled, returns
`Poll::Pending` once with an immediate wake-up, then appends `end`. Both `start`s must precede the
first `end`. Two identical such tools are enough, and they catch a serial dispatcher whichever order
it runs them in: serially one call appends both its markers before the next appends anything. No timer
is involved, and dispatch spawns no task of its own (R22).

The `Role::Tool` results are appended **in the model's call order, whatever order the tools
finished in**, so the provider's next request answers the calls in the order it made them. Witnessing
that needs an asymmetric pair: two of the fakes above given the same pending count finish in poll
order, so append order would match call order even for a dispatcher that appended as calls completed.
Given two whose second call finishes first, the results still arrive first-then-second. Every
dispatched call yields exactly one result and none yields two: success (R4), failure (R8), and an
unknown name (R7) all produce one.

Core does not deduplicate ids: two calls sharing an id yield two results carrying it.

If the `Completed` message's `stop` is `Length`, none of that round's calls are executed and each
gets one `Role::Tool` result whose content is exactly `truncated answer: tool call not executed`, so
the model can see the calls were rejected rather than performed. That text wins over R7's: a `Length`
round naming a tool that is not registered carries `truncated answer: tool call not executed`, because
the name was never looked up — execution, and so lookup, is what truncation skips.
`Event::ToolCall` and `Event::ToolResult` are still emitted per call (R19). The round still asked for calls, so R5's stop
condition does not fire and the loop re-asks.

This heading pins several observables — name matching, the concurrency witness, append order, the
`Length` rejection, duplicate ids — and is covered by several `_R3` tests rather than one, per the
waiver named under Public surface.

### R4: A tool result answers the call it came from

Verify: test

The result is a `Role::Tool` message whose `tool_call_id` is the id the provider put on the call,
and whose `content` is one `ContentBlock::Text` carrying what the tool returned — the
`Event::ToolResult` for that call carries that same text, so event and store never disagree about
what a tool answered.

### R5: The loop re-asks until a round asks for no tool calls

Verify: test

A provider that asks for a tool once, then answers, takes two provider calls and both requests are
observed by the provider. `CompletionRequest.messages` is exactly `store.messages(session)` at that
moment — nothing added, nothing dropped — so the second request holds the prompt, the first round's
assistant message, and its `Role::Tool` results, in that order.
The loop stops when a round reports no tool calls at all; a call that a round produced is answered —
executed, rejected for `Length`, or naming no tool — so a truncated round continues. The test is
structural, not the stop reason: only the presence of `ContentBlock::ToolCall` in a round's
`Completed` message decides whether the loop continues, so a round reporting
`StopReason::ToolUse` with no call blocks is the answering round, and one reporting
`StopReason::EndTurn` alongside a call continues.

### R6: The provider sees every registered tool

Verify: test

Each request's `tools` carries the `ToolSpec` of every tool registered on the agent, in
registration order, where registering means pushing onto `Agent::tools` before the agent goes into its
`Arc` — the `Vec` order *is* registration order, and there is no `register` method to reach for.
Registering two tools under one name yields two `ToolSpec` entries, one per
registration; the entries are told apart by the other fields they carry.

### R7: A call naming no registered tool is answered with an error

Verify: test

No registered tool is invoked for the name, and the provider receives a `Role::Tool` result for
that call id whose content is exactly `no such tool: <name>`. This is the text only when the round was
not truncated; a `stop` of `Length` carries R3's text for the same call, and the test distinguishes
them by the `Completed` message's `stop`, which the fake supplies.

### R8: A failing tool is answered with its error text

Verify: test

`Tool::call` returning `Err` produces a `Role::Tool` result whose content is the error's `Display`
text.

### R9: The turn stops at the provider-call limit

Verify: test

With `config.max_calls` set to *n* against a provider that always asks for a tool,
`Err(CoreError::LimitReached { calls: n })` and exactly *n* requests reach the provider; the
*n* + 1-th is never attempted. The budget counts every call to `Provider::complete`, including the
final answering call, and `calls` is the `Config` snapshot
taken on the turn's first poll (R24), which for a turn that is never reloaded is the value passed to
`Agent::new`. The limit is
checked before
`Provider::complete`, not before dispatch, so the round that exhausts the budget still dispatches
its tool calls and records them. With `max_calls = 1`, a provider that answers without tool calls
on its first response succeeds; with `max_calls = 0` no request reaches the provider, the stream
ends with `LimitReached { calls: 0 }`, and the user prompt is still recorded (R2).

### R10: A provider that cannot start a round ends the turn

Verify: test

`Provider::complete` itself returning `Err` makes the stream yield one
`Err(CoreError::Provider)` whose `source()`, `Display`-ed, equals the error text the provider
returned, and end; no further provider call is made, and no assistant message is appended — the
round never began, so nothing arrived to record.

### R11: An unknown session has no messages

Verify: test

Reading a session id that was never appended to returns an empty list and is not an error. The reason is
a contract on `SessionStore` — the first prompt on a session is always an id the store has not seen,
and an error there would make first use impossible — but the only implementation in scope is
`MemoryStore`, and this test asserts it through that implementation: its `messages` for an unseen id
returns an empty `Vec`. A later backend inherits the obligation without inheriting this test.

There is no `create`. A session exists once a message is appended to it, and a `create` would have
nothing to record: core's `SessionStore` has no session metadata — no identity beyond the id string,
no parent link, nothing to write down. That is what makes a create call worthless at this layer,
which is why one belongs to issue #6 rather than here.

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
append leaves that round's assistant message too. The fake fails only the call a test names, so the
test can still read back what was recorded and see exactly that.

### R16: Every agent names its own provider-call budget

Verify: test

`Agent::new` takes a `Config` whose `new` names `max_calls`, and `Config` has no `Default`.
`DEFAULT_MAX_CALLS` exists for a caller to pass and nothing further is claimed of it; R9 covers
behaviour at any named limit.

Both are compile facts about named items in the API, and those are decidable. That is the whole claim:
the fixture decides *these two names*. It cannot decide the wider promise that core invents no
budget-free way to build an agent at all — a hypothetical `Agent::with_defaults(provider, store)` would
defeat that promise and leave every fixture below in its expected state. The wider promise is therefore
a constraint on the implementation, checked at `impl` review, not an observable.

One `_R16` test compiles three small consumer programs against `tau-core` and asserts exit status —
a positive control that must build (three-argument `Agent::new` with
`Config::new(DEFAULT_MAX_CALLS)`) proves the fixtures and the toolchain are wired, then
`Config::default()` and a two-argument `Agent::new` must each fail to build.
No `trybuild`: `std::process::Command` running `cargo check --manifest-path` on a fixture
crate. Each fixture manifest carries an empty `[workspace]` table: verified on this toolchain that a
non-member nested inside a workspace fails *either* way with exit 101 — "current package believes it's
in a workspace when it's not" — which would fail the positive control for a reason unrelated to R16 and
read as a passing negative. One test rather than three, because each invocation is a fresh compile. The
negatives have distinct expected diagnostics, both measured on this toolchain: the arity fixture
fails with E0061, `this function takes 3 arguments but 2 arguments were supplied`, and the
`Config::default()` fixture with E0599, whose message reports no associated function or constant
named "default" found for the struct.

The judgement the positive control leaves a human is that these are the intended paths: `Agent`'s
fields are `pub`, so a caller can overwrite `config` after construction, and this requirement claims
only that core supplies no defaulted path, not that core forbids later mutation (R24 governs when a
change takes effect).

### R17: The loop never synthesises a `Role::System` or `Role::Developer` message

Verify: test

Nothing core appends writes `Role::System` or `Role::Developer`: a turn that uses tools leaves every
recorded message `User`, `Assistant`, or `Tool`. On a session with no stored history, the provider's
first request for it holds the user prompt and nothing else — the assertion is that no standing
instruction was synthesised, not that no stored history is replayed: a session that already holds
messages is sent exactly what R5 says it is sent, history included, so a test that seeded or ran a
prior turn asserts the absence of `Role::System` and `Role::Developer` and not the message count.
System-prompt management belongs to a later issue.

### R18: A second turn on an append-log session replays the stored history

Verify: test

After one `prompt` on a session, a second `prompt` on the same session sends a first request of the
transcript the first turn left — its user prompt, then its assistant message — plus the new prompt,
so the provider sees the whole conversation. Asserted through `MemoryStore`, whose
`messages` is the append log read verbatim.

That equality is a property of an append-log store, not of `SessionStore`: a store holding a
compaction or a summary has a replay set that is a *derived view* of what it holds, and core reading
through `messages` would either send the summary's contents as if they were turns or send the whole
log and defeat the compaction. R5's `CompletionRequest.messages == store.messages(session)` is the
same assumption stated for the middle of a turn. Both are issue #6's to settle, where the store grows
the metadata and the second read path that make a derived view representable; here they hold only for
a store with no summaries.

### R19: A turn is a stream that ends once, with `Answer` or one error

Verify: test

For a stream drained to its end: it ends either with `Event::Answer` or with exactly one `Err`,
never both and nothing after the end; every `ProviderEvent::Text` the provider emitted appears in
order as an `Event::Text` with its text unchanged, and every `ProviderEvent::Thinking` appears in
order as an `Event::Thinking` with its text unchanged; `Event::Answer` carries the text and the
`stop` of the message the answering round reported, or `StopReason::EndTurn` when it reported none. That
substitution belongs to the event alone: the stored message keeps `stop: None` as reported (R2 records
it unchanged), so an `_R2` assertion on the stored message and an `_R19` assertion on the event
legitimately disagree about that one field and neither is wrong.
Core stops polling a provider stream at its `Completed`, and treats a stream that ends without one as
a failed round, so a provider cannot end a round by returning `Ok(None)`. Dispatch keys on the same
report, so nothing runs from such a round either. It has no provider error behind it, so core authors
the failure text itself; R20 owns that case, its text, and what it records.

Every call that reaches the dispatch step, including one naming no registered tool and one in a
`Length` round, appears as `Event::ToolCall` with its arguments already complete. In a round of
several calls the `Event::ToolCall` items are all emitted in call order before the first
`Event::ToolResult`, and the results arrive in call order whatever order the tools finished in (R3),
so an event stream never shows a result for a call it has not shown. Orphans are possible only at the
tail, and only from a `Storage` failure on a result's append: every call in a round is announced before
its first result, above, and results are then appended and emitted in call order one at a
time, so a failed append ends the turn there and every call from that one onward is a `ToolCall` with no
`ToolResult` following it, while only results whose appends succeeded are stored and emitted (R15). That
agreement between transcript and stream holds because `SessionStore::append` promises an `Err` leaves
the session unchanged; a fake that mutates then fails would show a result in the store with no event.
Each result carries its call's
id, and an unknown name carries R7's text unless the round was truncated, which carries R3's (R7).
That pairing is observable only while a round's ids are distinct, which is why R3's duplicate-id case
is asserted on the stored `Role::Tool` messages and
not on the event stream.

A turn that ends in `Err` ends at that `Err`: a provider stream that failed before its `Completed` dispatched nothing (R20), so its calls
produced no `ToolCall` event at all (R20).

This heading pins several observables — the delta order, `ToolCall`/`ToolResult` pairing, terminal
`Answer` or one `Err`, the stored-`stop` exception above — and is covered by several `_R19` tests
rather than one, per the waiver named under Public surface.

### R20: A provider stream failing mid-round keeps what arrived and dispatches nothing

Verify: test

A `ProviderEvent` stream yielding `Err` after some deltas makes the stream yield one
`Err(CoreError::Provider)` whose `source()`, `Display`-ed, equals the error text, and end. No further
provider call is made.

Persisting that partial can itself fail, and then the store owns the outcome: appending it failing ends
the turn with `Err(CoreError::Storage)`, not `Provider`, and with no further provider call (R15) — a
round that failed for provider reasons and then could not write its partial reports the write. The
partial is recorded, not thrown away: one `Role::Assistant` message is appended whose content is
`vec![ContentBlock::Text(t)]` for `t` the concatenation of the `ProviderEvent::Text` deltas in order
(empty `content` if none arrived), with `stop == StopReason::Error`. It carries no
`ContentBlock::ToolCall` — a replayed call with no matching `Role::Tool` result is a request every
provider rejects, and dispatch waited for a round that never completed — and no reasoning block, since
persisting one needs the signature only a completed round reports (R23). Deltas already forwarded to
the consumer are not re-emitted, and this is one message, not one per delta (R2).

Nothing is dispatched from a failed round: a round that yielded `ProviderEvent::ToolCall` before its
`Err` records no tool result, and none of its calls appear as `Event::ToolCall` (R19), because
dispatch waits for the round to report `Completed`, per the tool-arguments decision above.

A stream that ends without ever reporting `Completed` is that same failed round with no provider
error behind it: the turn's stream yields one `Err(CoreError::Provider(s))` with `s` exactly
`provider stream ended without a completed message`, then ends, makes no further provider call,
and records the partial exactly as above. `Ok(None)` is never a way to end a round successfully
(R19), so it cannot produce an `Answer`.

### R21: A turn makes no progress until it is read, and stops when abandoned

Verify: test

`prompt` does no work until the returned stream is first polled, so dropping a stream that was never
polled appends nothing at all — not even the user prompt. Dropping it after some items stops the
provider: the provider stream it was holding is dropped, witnessed by a `Drop` guard the provider
owns, and nothing that had not already been appended is appended. Abandoning
mid-turn therefore keeps the prompt and any completed rounds (R2), and the never-polled case is the
only abandonment that leaves the transcript empty.

The two units are distinct and both are asserted. Persistence happens once per completed message, so
a dropped round is not recorded half-written; and a round that was cut short by *core being dropped*
records nothing, because a dropped stream runs no code to append with. That is the asymmetry with
R20, and it belongs to pull plus no-spawn: a provider stream that fails while core is still driving
it leaves a partial message (R20), and one the consumer abandoned leaves nothing. A consumer that
wants an abandoned turn recorded has to finish reading it.

### R22: A turn runs on whichever thread drives it

Verify: test

Same-thread polling is the observable property asserted here; it is what makes the two hold, and it does
not prove the absence of every internal spawn. Driving a turn with `futures::executor::block_on` runs the
provider's `complete` and every poll of its stream on the calling thread, and runs every `Tool` poll on
it too — the `ThreadId` seen inside the provider *and* inside each `Tool::call` equals the one in the
test, for the whole turn. A tool's `call` must record its thread on each poll, including one that returns
`Pending`, because an implementation that dispatches tools on a worker thread still shows the right
thread inside the provider and would otherwise pass. The stream `prompt` returns is `Send + 'static`,
checked at compile time by a helper generic over `S: Stream + Send + 'static`, so a consumer can move it
to another thread or hand it to a task runtime core has never heard of. Both are asserted for one turn's
stream; merging several turns is not a requirement of this issue, so nothing in a test for this id should
reach for `select_all`.

A round's concurrent tool dispatch (R3) is the same task polling several futures, not a task per
tool, so it does not contradict this.

This heading pins two observables — thread identity across a whole turn, and the `Send + 'static`
bound on the returned stream — and is covered by several `_R22` tests rather than one, per the
waiver named under Public surface.

### R23: Provider-reported blocks are stored and replayed untouched

Verify: test

A round whose `Completed` message carries a `ContentBlock::Reasoning` is appended with those blocks
exactly as reported — same `text`, same `signature`,
same `redacted`, same order — and a second `prompt` on that session sends them back to the provider
unchanged. The fakes assert this by value: the bytes a provider handed core out of a signature come
back byte-identical, because core neither rewrites nor drops them. This is the contract Anthropic
enforces with a 400 on an altered thinking signature and Responses relies on for stateless
multi-turn continuity; core cannot recompute either, so it must not touch them.

Core never invents such a block. A round reported without reasoning blocks records no reasoning block,
and `Event::Thinking` forwarding does not create stored text: only what `Completed` carried is
recorded (R2).

### R24: Configuration reloads at turn boundaries, never mid-turn

Verify: test

`prompt` copies `config` out of its `RwLock` once, on the turn's first poll (R21: a turn does no work
until its stream is polled, and copying is no work), and uses that snapshot for the turn's whole life.
A reload that lands *mid-turn* — after the turn's first poll, before its stream ends — does not
change the running turn: a turn whose first poll happened under `max_calls = 8` still ends after 8
provider calls if `set_config(Config::new(1))` lands after that poll, and only a *later* `prompt`
sees the new value. That is what keeps R9's "limit reached after *n* calls" deterministic regardless
of when a reload lands; the
writable program needs a provider whose stream is gated before its first item: poll once to `Pending`
(that poll is the turn's first, so the snapshot is taken under the old limit), then `set_config`, then
release the gate and drain. Asserting after a `Ready` item is not enough — an implementation that took
the snapshot when the provider's first item arrived, rather than on the first poll, passes that and
fails this.
A `set_config` landing between the `prompt` call and the first poll *is* seen by the turn, because
the snapshot is taken on the first poll and not inside `prompt` — `prompt` is a generator whose body
does not run until it is polled. So a test that wants a turn to start under the old limit reloads
after the first poll; one that wants it under the new limit reloads before polling at all, and a
`LimitReached` from that turn reports the new limit (R9).

### R25: A poisoned lock does not end a turn

Verify: test

Poisoning either public lock — `Agent::store` or `Agent::config` — without changing what it guards
leaves a later `prompt` yielding what it would have yielded otherwise: the turn's items, then `Answer`
or exactly one `Err`. Not a panic, and not a third terminal outcome.

Poison it the way that actually poisons, which differs per lock and is what makes the test writable:
for `Agent::config` panic while holding the **write** guard, and for `Agent::store` the `Mutex` guard.
A panicking *read* guard does not poison an `RwLock` — measured on this toolchain — so a recipe that
poisoned `config` through `read()` would find an unpoisoned lock, pass against an implementation that
`unwrap()`s, and prove nothing. A lock poisoned by a writer does fail a later `read()`, which is the
state the turn must survive. Join the thread expecting `Err`, then drive a turn that is known to
succeed against the same `Agent` and assert it yields its items and its terminal `Answer`: recovery is
observed through what the turn yields, never by reading a guard. The fixture must not change what the
lock guards, so the turn's expected outcome is the one from before the poison; an implementation that
`unwrap()`s panics instead, which is the failure this asserts.

### R26: A round naming one registered tool twice dispatches both calls

Verify: test

Register one tool. A round whose `Completed` message carries two calls naming it, with different
`args`, dispatches both: the tool is entered twice, each entry receiving the `args` of its own call,
and two `Role::Tool` results are stored in call order (R3). No call is dropped and none is answered
with the other's arguments.

This is what `tools: Vec<Arc<dyn Tool>>` is for, and it is the only requirement that constrains that
field. `prompt` returns a `BoxStream<'static, _>`, so a round's futures must own their tool rather
than borrow it, and one `Box<dyn Tool>` can be moved into one future — a second call to the same
registration has nothing left to own. Measured on this toolchain that a *single* call's future is
`'static` under `Box` exactly as under `Arc`, so `'static`-ness is not the axis and cloneable ownership
is. A dispatcher that resolves names to an index and runs one future per registration would answer the
second call with the first's result, or not at all.

## Out of scope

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
