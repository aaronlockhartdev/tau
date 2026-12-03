# Spec: Tau core (minimal)

Issue #3. This makes the `tau` package the core library: the message model, the provider and tool
interfaces, the session-store interface, and the turn loop that drives them. Nothing talks to a real
model or a real database here — that is what the adapter crates are for, and none of them exist yet.

Everything below is testable without a network or an executor: the acceptance tests implement
`Provider`, `Tool` and `SessionStore` in-process and assert on what each receives and returns.

## Proposed shape

| Decision | Proposal | Why |
| --- | --- | --- |
| sync vs async | **Synchronous traits.** | Executor-agnostic by construction, zero dependencies, and every acceptance test is a plain `#[test]`. An async adapter wraps `prompt` in `spawn_blocking`. |
| dependencies | **None.** `Box<dyn Error + Send + Sync>` for caller errors; tool arguments and parameter schemas stay JSON *text*. | Parsing them in core would force `serde_json` on every caller for a convenience core does not need. |
| crates | **The root `tau` package is the core.** No `crates/tau-core` yet. | The root manifest already says adapters "depend on this package as a library"; the acceptance target already lives here. |
| `tau-storage`, `tau-providers` | **Deferred** to the issues that add a real backend or a real provider. Core ships `MemoryStore` only. | A crate with one trait and no implementation is a directory, not a subsystem. |
| provider-call limit | `Config::max_provider_calls`, default **8**, error on exceed. | A runaway loop must stop by default, and the test sets its own limit. |
| tool failure | Fed back to the provider as that call's result. | The model can recover; aborting a turn over one bad call wastes the work already done. |
| streaming | Out of scope. | Needs a callback or stream type in `Provider`, which changes the interface every adapter implements. |

## Public surface

The shape the requirements below are asserted through. Names may change; the observable behaviour
may not.

```rust
pub enum Role { System, User, Assistant, Tool }

pub struct ToolCall { pub id: String, pub name: String, pub args: String } // args: JSON text

pub struct Message {
    pub role: Role,
    pub content: String,
    pub tool_calls: Vec<ToolCall>,     // used by Role::Assistant
    pub tool_call_id: Option<String>,  // used by Role::Tool: the call this answers
}

pub struct ToolSpec { pub name: String, pub description: String, pub parameters: String } // parameters: JSON Schema text

pub struct CompletionRequest { pub messages: Vec<Message>, pub tools: Vec<ToolSpec> }
pub struct Completion { pub message: Message }

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

pub trait Provider {
    fn complete(&self, req: &CompletionRequest) -> Result<Completion, BoxError>;
}

pub trait Tool {
    fn spec(&self) -> ToolSpec;
    fn call(&self, args: &str) -> Result<String, BoxError>; // Err text goes back to the model
}

pub trait SessionStore {
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError>;
    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError>;
}

pub struct MemoryStore; // SessionStore, in-process

#[derive(Default)] // max_provider_calls defaults to 8
pub struct Config { pub max_provider_calls: u32 }

pub enum CoreError {
    Provider(BoxError),
    Storage(BoxError),
    LimitReached { calls: u32 },
}

pub struct Agent<P: Provider, S: SessionStore> {
    pub provider: P,
    pub store: S,
    pub tools: Vec<Box<dyn Tool>>,
    pub config: Config,
}

impl<P: Provider, S: SessionStore> Agent<P, S> {
    /// One user turn: append the prompt, call the provider until an answer has no
    /// tool calls, return the final assistant text.
    pub fn prompt(&mut self, session: &str, text: &str) -> Result<String, CoreError>;
}
```

A field a role does not use is empty or `None`. Core does not reject nonsense combinations (a
`Role::User` carrying `tool_calls`); an adapter that cannot map one says so in its own error.

## Requirements

### R1: A provider answer with no tool calls ends the turn

Verify: test

`prompt` returns the `content` of that answer unchanged.

### R2: The session records every message the turn produces, in order

Verify: test

The user prompt comes first, then the assistant answer, then — for a turn that used tools — each
assistant call message and each tool result, in the order they happened. `SessionStore::messages`
for that session is the transcript.

### R3: Each tool call in an answer is dispatched to the registered tool

Verify: test

The tool whose `spec().name` matches the call name receives the call's `args` text verbatim, once,
in the order the calls appeared.

### R4: A tool result answers the call it came from

Verify: test

The result is a `Role::Tool` message whose `tool_call_id` is the id the provider put on the call,
and whose `content` is what the tool returned.

### R5: The loop re-asks the provider until an answer has no tool calls

Verify: test

A provider that asks for a tool once, then answers, takes two provider calls and both requests are
observed by the provider; the second request contains the tool result.

### R6: The provider sees every registered tool

Verify: test

Each request's `tools` carries the `ToolSpec` of every tool registered on the agent, and an agent
with no tools sends an empty list.

### R7: A call naming no registered tool is answered with an error

Verify: test

The provider receives a `Role::Tool` result for that call id whose content says no such tool
exists, and the turn continues to the next provider call.

### R8: A failing tool is answered with its error text

Verify: test

`Tool::call` returning `Err` produces a `Role::Tool` result whose content is the error's `Display`
text, and the turn continues to the next provider call.

### R9: The turn stops at the provider-call limit

Verify: test

With `max_provider_calls` set to *n* against a provider that always asks for a tool, `prompt`
returns `CoreError::LimitReached { calls: n }` after exactly *n* provider calls.

### R10: A provider failure ends the turn

Verify: test

`Provider::complete` returning `Err` makes `prompt` return `CoreError::Provider` carrying that
error; no further provider call is made.

### R11: An unknown session has no messages

Verify: test

`SessionStore::messages` for a session id that was never appended to returns an empty list and is
not an error.

### R12: Sessions in one store are isolated

Verify: test

Appending to session `a` and session `b` leaves each session's `messages` containing only its own,
in its own order.

## Out of scope

Streaming, cancellation, retry and backoff, token counting, subagents, MCP, parallel tool
execution, on-disk storage formats, provider implementations, system-prompt management, and any
crate other than this one.
