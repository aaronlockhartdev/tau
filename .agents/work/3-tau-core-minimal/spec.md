# Spec: Tau core (minimal)

Issue #3 adds the `tau-core` crate: the message model, the provider and tool
interfaces, the session-store interface, and the turn loop that drives them. Nothing talks to a
real model or a real database here — that is what the adapter crates are for, and none exist yet.

Everything below is testable without a network or an executor: the acceptance tests implement
`Provider`, `Tool` and `SessionStore` in-process and assert on what each receives and returns.

## Proposed shape

| Decision | Proposal | Why |
| --- | --- | --- |
| sync vs async | **Synchronous traits.** | Executor-agnostic by construction, and every acceptance test is a plain `#[test]`. An async adapter drives an `Agent` it owns on a thread of its choosing; adding the `Send + 'static` bounds that would let it hand one off is that adapter's call, not core's. |
| dependencies | **`thiserror` and `serde_json`.** `CoreError` derives `Error`; tool arguments and parameter schemas are `serde_json::Value`. | Both remove code rather than add it: the `Display`/`Error` impls `CoreError` needs are otherwise hand-written, and every provider hands us parsed JSON, so a `String` here means each adapter reparses the same bytes. Expected cost, from a scratch crate on this toolchain carrying the same two deps at the same edition — 13 lockfile entries, of which the code linked beyond the two crates is `itoa`, `memchr`, `zmij` and `serde_core`. `tau-core` itself takes nothing else, so the lockfile delta lands with the implementation. |
| crates | **`crates/tau-core` is the core.** The root `tau` package stays the workspace anchor and the acceptance harness (`tests/acceptance/`), depending on `tau-core` as a `dev-dependency`. | Issue #3 names `tau-core`, and the root manifest already says members land under `crates/`. The harness shares `serde_json` with core through `[workspace.dependencies]` so its `json!` literals are the same type core's fields take; see the `Value` re-export below. |
| `tau-storage`, `tau-providers` | **Deferred** to the issues that add a real backend or a real provider. Core ships `MemoryStore` only. | A crate with one trait and no implementation is a directory, not a subsystem. |
| loop-call limit | `Agent::max_calls`, defaulting to `DEFAULT_MAX_CALLS` = **8**; exceeding it errors. | A runaway loop must stop by default. The number is configuration, so core only takes it as a parameter; `tau-config` owns where it comes from once that crate exists. |
| tool failure | Fed back to the provider as that call's result. | The model can recover; aborting a turn over one bad call wastes the work already done. |
| streaming | Out of scope. | Needs a callback or stream type in `Provider`, which changes the interface every adapter implements. |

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion { pub message: Message }

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

pub trait Provider {
    fn complete(&self, req: &CompletionRequest) -> Result<Completion, BoxError>;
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

pub use serde_json::Value; // the harness names this, never the `serde_json` crate directly

pub struct Agent<P: Provider, S: SessionStore> {
    pub provider: P,
    pub store: S,
    pub tools: Vec<Box<dyn Tool + Send + Sync>>,
    pub max_calls: u32,
}

impl<P: Provider, S: SessionStore> Agent<P, S> {
    /// Defaults applied; a caller overrides `tools` and `max_calls` by field.
    pub fn new(provider: P, store: S) -> Self {
        Self { provider, store, tools: Vec::new(), max_calls: DEFAULT_MAX_CALLS }
    }
    /// One user turn: append the prompt, call the provider until an answer has no
    /// tool calls, return the final assistant text.
    pub fn prompt(&mut self, session: &str, text: &str) -> Result<String, CoreError>;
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

`prompt` returns the `content` of that answer unchanged, the provider is asked exactly once, and
no registered tool is invoked.

### R2: The session records every message the turn produces, in order

Verify: test

Against `Agent` configured with `MemoryStore`, the transcript for the session, in append order,
is: the user prompt; then, for each provider round trip whose answer carried calls, that
assistant message followed by one `Role::Tool` result per call in call order; then the answering
assistant message, once, last.
turn that used no tools records exactly two messages.

Appends are immediate and never rolled back: after `prompt` returns — success, `Provider`,
`Storage`, or `LimitReached` — `messages` holds exactly what was appended up to the failure point,
starting with the user prompt — except when that append itself failed, leaving the transcript
empty.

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

With `max_calls` set to *n* against a provider that always asks for a tool, `prompt` returns
`CoreError::LimitReached { calls: n }` and exactly *n* requests reach the provider; the *n* + 1-th
is never attempted. The budget counts every call to `Provider::complete`, including the final
answering call, and `calls` is the configured limit. The round that exhausts the budget still
dispatches its tool calls and records them: the limit is checked before `Provider::complete`, not
before dispatch. With `max_calls = 1`, a provider that answers without tool calls on its first
response succeeds; with `max_calls = 0` no request reaches the provider and `prompt` returns
`LimitReached { calls: 0 }`.

### R10: A provider failure ends the turn

Verify: test

`Provider::complete` returning `Err` makes `prompt` return `CoreError::Provider` whose `source()`,
`Display`-ed, equals the error text the provider returned; no further provider call is made.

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
asked again and `prompt` returns the final answer rather than an error.

### R15: A session-store failure surfaces as a storage error

Verify: test

A `SessionStore` whose `append` or `messages` returns `Err` makes `prompt` return
`CoreError::Storage` whose `source()`, `Display`-ed, equals that error text, and no provider call
follows a failed append.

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

## Out of scope

Streaming, cancellation, wall-clock deadlines (a synchronous loop cannot interrupt a stuck
`Provider::complete`; bounding one needs an injected clock, so `max_calls` is the only guard this
issue ships), retry and backoff, token counting, subagents, MCP, parallel tool execution, on-disk
storage formats, provider implementations, system-prompt management, configuration loading
(`tau-config`, which does not exist yet), and any crate other than `tau-core`.
