//! `tau-core` — the message model, the provider and tool interfaces, the session-store interface,
//! and the turn loop that drives them (issue #3).
//!
//! Nothing here talks to a real model or a real database: that is what the adapter crates are for.
//!
//! Two properties every caller can rely on:
//!
//! * **Pull, never spawn.** `prompt` returns a `BoxStream` that does no work until it is polled
//!   (R21), runs the provider, the tools and the store on whichever thread polls it (R22), and needs
//!   no task runtime. Dropping the stream abandons the turn.
//! * **Round-granular persistence.** A round's assistant `Message` is appended when the provider
//!   reports it `Completed`, before its tools run; each `Role::Tool` result follows in the model's
//!   call order; a request carries exactly the transcript the store held at the moment of the call
//!   (R5).

mod model;
mod store;
mod stream;
mod traits;
mod turn;

use std::sync::{Arc, Mutex, RwLock};

pub use crate::model::{
    BoxError, CompletionRequest, ContentBlock, Event, Message, ProviderEvent, Role, StopReason,
    ToolCall, ToolSpec,
};
pub use crate::store::{MemoryStore, SessionStore};
pub use crate::traits::{Provider, Tool};

// The names an `impl` of these traits must reach for: the attribute its `impl` blocks carry, the
// stream type in `Provider::complete`'s signature, and the `Value` tool arguments travel as — so no
// consumer can quietly link a second `serde_json` and lose `arbitrary-precision`.
pub use async_trait::async_trait;
pub use futures_core::stream::BoxStream;
pub use serde_json::Value;

/// A suggested value for [`Config::max_calls`]. Suggested, not applied: core never supplies a budget
/// behind a caller's back (R16).
pub const DEFAULT_MAX_CALLS: u32 = 8;

/// The tool result content for a round cut off by an output limit (R3).
pub(crate) const TRUNCATED_ANSWER: &str = "truncated answer: tool call not executed";

/// The `CoreError::Provider` text for a provider stream that ended without reporting `Completed`
/// (R20). Core authors it, because there is no provider error behind that failure.
pub(crate) const NO_COMPLETED: &str = "provider stream ended without a completed message";

/// Why a turn ended in core's own error type. Every variant renders distinct, non-empty `Display`
/// text, so a consumer can show it without unwrapping.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("provider: {0}")]
    Provider(#[source] BoxError),
    #[error("session store: {0}")]
    Storage(#[source] BoxError),
    #[error("provider call limit reached after {calls} calls")]
    LimitReached { calls: u32 },
}

/// Turn-scoped configuration, reloadable at turn boundaries (R24). `#[non_exhaustive]` with a `new`
/// that names the budget and **no `Default`**, so no construction path supplies a budget behind a
/// caller's back (R16). Adding a field here is additive. `Clone` because a turn copies the snapshot
/// rather than holding a guard across an `await`.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Config {
    pub max_calls: u32,
}

impl Config {
    pub fn new(max_calls: u32) -> Self {
        Self { max_calls }
    }
}

/// The loop: a provider, a store, the tools registered on it, and the provider-call budget.
///
/// `store` and `config` are interior-mutable because `prompt` streams, so it takes `&self` — and
/// `prompt` needs `Arc<Self>`, which is what the `Send + Sync` bounds on [`Provider`] and [`Tool`]
/// are for.
pub struct Agent<P: Provider, S: SessionStore> {
    pub provider: P,
    /// Never locked across an `await`: a held `MutexGuard` would make the turn's future non-`Send`
    /// (R22). Every read and write takes the guard inside a non-`async` call and drops it there.
    pub store: Mutex<S>,
    /// Registration order *is* the order every request reports these in (R6), and the first match for
    /// a name wins (R3). Registering means pushing here before the agent goes into its `Arc`.
    pub tools: Vec<Arc<dyn Tool>>,
    /// Copied once, on the turn's first poll (R21, R24).
    pub config: RwLock<Config>,
}

impl<P: Provider, S: SessionStore> Agent<P, S> {
    /// No default is applied: the caller names the budget, typically `Config::new(DEFAULT_MAX_CALLS)`.
    pub fn new(provider: P, store: S, config: Config) -> Self {
        Self {
            provider,
            store: Mutex::new(store),
            tools: Vec::new(),
            config: RwLock::new(config),
        }
    }

    /// Swap configuration. Takes effect on the next turn's first poll; a turn already polled keeps
    /// the snapshot taken on its first poll (R24).
    pub fn set_config(&self, config: Config) {
        *self
            .config
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = config;
    }
}

impl<P: Provider + 'static, S: SessionStore + Send + 'static> Agent<P, S> {
    /// One user turn, as a stream of [`Event`]s ending in `Answer` or exactly one `Err` (R19).
    ///
    /// Does nothing until the stream is first polled (R21), and copies the `Config` snapshot on that
    /// poll (R24), so a `set_config` landing between this call and the first poll *is* seen by this
    /// turn. The stream owns the `Arc`, the session id and the text, so it outlives this call.
    ///
    /// Those two terminal items are what core *reports*, and they are the only ones it reports: a
    /// panic from `Tool::call` unwinds out of the poll instead of arriving as an `Err` (R8, R14), and
    /// the stream is spent by that unwind, so the consumer drops it rather than polling it again.
    /// Nothing in core catches a panic, so a tool that wants to be answered turns its own panic into
    /// an `Err` inside its `call`.
    pub fn prompt(
        self: &Arc<Self>,
        session: &str,
        text: &str,
    ) -> BoxStream<'static, Result<Event, CoreError>> {
        let agent = Arc::clone(self);
        let session = session.to_string();
        let text = text.to_string();
        crate::stream::turn_stream(move |out| Box::pin(turn::run(agent, session, text, out)))
    }
}

/// The `Role::User` message a turn appends before it does anything else (R2).
pub(crate) fn user_message(text: &str) -> Message {
    Message {
        role: Role::User,
        content: vec![ContentBlock::Text(text.to_string())],
        tool_call_id: None,
        stop: None,
    }
}

#[cfg(test)]
mod tests;
