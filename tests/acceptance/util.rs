//! Shared fixtures for the `tau-core` acceptance suite (issue #3).
//!
//! Everything here is written from the public surface `.agents/work/3-tau-core-minimal/spec.md`
//! declares. That surface now exists in `crates/tau-core`, and these fixtures are what pin it; the
//! type-checking against the spec's surface block that happened in a scratch crate before the
//! implementation landed (see `acceptance.md`) is history, not the current state of this tree.
//!
//! Naming rule for this suite: a fixture is a *plain* type, and the test-local fakes are generic
//! wrappers over it. That matters in an edition-2024 test crate: a `#[async_trait] impl` in a module
//! that has no `use tau_core::*;` would otherwise have to write a 6-segment path for every type in
//! the surface (`crate::util::tau_core::ToolCall`, …). `util` is the one module that glob-imports the
//! surface, and it re-exports the names so a sibling module can say `util::ToolCall`.
// `allow` rather than `expect`: whether this fires depends on which fixtures the sibling modules
// happen to reach for, so an unfulfilled expectation would be a false alarm on a tree where every
// fixture is live.
#![allow(
    dead_code,
    reason = "shared across modules; not every fixture is used by every file"
)]

pub use tau_core::*;
// `tau-core` re-exports `async_trait` because an impl of `Provider` or `Tool` names the attribute it
// was declared with — and it must be *that* crate's attribute, or the generated signatures do not
// match (`error[E0195]`). So the harness never declares `async_trait` itself.
pub use std::sync::Arc;
pub use tau_core::async_trait;

/// The harness's own async plumbing. Deliberately NOT picked up through `tau_core`: the spec names
/// `futures` as a harness dev-dependency precisely so a turn driven here does not depend on core for
/// its runtime. `block_on` exists because core never spawns (R22).
pub use futures::executor::block_on;
pub use futures::stream as fstream;
pub use futures::task::Poll;
pub use futures::{FutureExt, StreamExt};
pub use serde_json::json;

/// Poll a stream exactly once and report whether it was `Pending`.
///
/// `now_or_never`, not a `poll_fn` inside `block_on`: `block_on` *parks the thread* when a future
/// returns `Pending`, so polling a parked stream that way waits for a wake-up the harness has no
/// reactor to deliver. Measured — the draft that did that hung here forever.
///
/// R24 depends on this: its reload must land after the turn's first poll and before the provider
/// stream's first item, and only a poll that can observe `Pending` separates those two moments.
pub fn poll_once<S>(stream: &mut S) -> Poll<Option<S::Item>>
where
    S: futures::Stream + Unpin,
{
    match stream.next().now_or_never() {
        Some(item) => Poll::Ready(item),
        None => Poll::Pending,
    }
}

/// Drive a whole turn on the calling thread and take its items.
pub fn drain<S>(mut stream: S) -> Vec<Result<Event, CoreError>>
where
    S: futures::Stream<Item = Result<Event, CoreError>> + Unpin,
{
    block_on(async {
        let mut out = Vec::new();
        while let Some(item) = stream.next().await {
            out.push(item);
        }
        out
    })
}

/// The same, asserting the turn succeeded: returns its `Event`s and fails the test naming `id` if
/// the stream ended in `Err` or produced no terminal `Answer`.
pub fn drain_ok(id: &str, stream: BoxStream<'static, Result<Event, CoreError>>) -> Vec<Event> {
    let items = drain(stream);
    let mut events = Vec::new();
    for item in items {
        match item {
            Ok(event) => events.push(event),
            Err(err) => panic!("{id}: turn ended in {err:?}, expected Answer"),
        }
    }
    assert!(
        matches!(events.last(), Some(Event::Answer { .. })),
        "{id}: last item is {:?}, expected Event::Answer",
        events.last()
    );
    events
}

/// One item, formatted. The stable key every "what did the consumer see" assertion compares: it
/// carries the variant and its payload, so a wrong `StopReason` or a lost delta shows up.
pub fn show(event: &Event) -> String {
    format!("{event:?}")
}

/// Everything the consumer saw, as one string for a whole-turn comparison.
pub fn show_all(events: &[Event]) -> String {
    events.iter().map(show).collect::<Vec<_>>().join(", ")
}

/// A `BoxError` from a bare string, spelled once so fixtures do not each invent their own.
pub fn boxed_err(text: &str) -> BoxError {
    // `From<String>` is the std impl that boxes a bare message; `Box::new` would need
    // `String: Error`, which does not hold.
    text.to_string().into()
}

pub fn text(s: &str) -> ContentBlock {
    ContentBlock::Text(s.to_string())
}

pub fn call(id: &str, name: &str, args: Value) -> ContentBlock {
    ContentBlock::ToolCall(ToolCall {
        id: id.to_string(),
        name: name.to_string(),
        args,
    })
}

pub fn raw_call(id: &str, name: &str, args: Value) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        name: name.to_string(),
        args,
    }
}

pub fn reasoning(text: &str, signature: Option<&str>, redacted: bool) -> ContentBlock {
    ContentBlock::Reasoning {
        text: text.to_string(),
        signature: signature.map(str::to_string),
        redacted,
    }
}

/// An assistant round, the way a `ProviderEvent::Completed` reports one.
pub fn assistant(content: Vec<ContentBlock>, stop: Option<StopReason>) -> Message {
    Message {
        role: Role::Assistant,
        content,
        tool_call_id: None,
        stop,
    }
}

pub fn user(text: &str) -> Message {
    Message {
        role: Role::User,
        content: vec![ContentBlock::Text(text.to_string())],
        tool_call_id: None,
        stop: None,
    }
}

pub fn tool_result(id: &str, content: &str) -> Message {
    Message {
        role: Role::Tool,
        content: vec![ContentBlock::Text(content.to_string())],
        tool_call_id: Some(id.to_string()),
        stop: None,
    }
}

pub fn spec(name: &str) -> ToolSpec {
    ToolSpec {
        name: name.to_string(),
        description: format!("{name} description"),
        parameters: json!({"type": "object"}),
    }
}

/// Read a session back out of a live agent, through the store's own `SessionStore` impl. Never
/// holds the lock across an `await` (and never across a provider call).
pub fn transcript<P: Provider, S: SessionStore>(
    agent: &Agent<P, S>,
    session: &str,
) -> Vec<Message> {
    let guard = agent
        .store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .messages(session)
        .expect("read transcript for assertion")
}

pub fn events_of(items: &[Result<Event, CoreError>]) -> Vec<Event> {
    items
        .iter()
        .map(|item| match item {
            Ok(event) => event.clone(),
            Err(err) => panic!("expected an Ok event, stream yielded {err:?}"),
        })
        .collect()
}

pub fn answer_of(items: &[Result<Event, CoreError>]) -> (String, StopReason) {
    for item in items.iter().rev() {
        if let Ok(Event::Answer { text, stop }) = item {
            return (text.clone(), stop.clone());
        }
    }
    panic!("no Event::Answer in {items:?}");
}

pub fn terminal_error(items: &[Result<Event, CoreError>]) -> CoreError {
    for item in items.iter().rev() {
        if let Err(err) = item {
            return clone_core_error(err);
        }
    }
    panic!("no Err in stream: {items:?}");
}

/// `CoreError` is `Debug` but not `Clone`, and its payload is a boxed `dyn Error`; the suite needs
/// to assert on the same error after the stream is gone, which this does without asking core for a
/// bound the surface does not declare.
pub fn clone_core_error(err: &CoreError) -> CoreError {
    match err {
        CoreError::Provider(source) => CoreError::Provider(source.to_string().into()),
        CoreError::Storage(source) => CoreError::Storage(source.to_string().into()),
        CoreError::LimitReached { calls } => CoreError::LimitReached { calls: *calls },
    }
}

/// The text R10/R15/R20 compare against `Error::source()`'s `Display`.
pub fn source_text(err: &CoreError) -> Option<String> {
    std::error::Error::source(err).map(|source| source.to_string())
}

pub fn only_error(items: &[Result<Event, CoreError>]) -> CoreError {
    let errors: Vec<&CoreError> = items
        .iter()
        .filter_map(|item| item.as_ref().err())
        .collect();
    assert_eq!(
        errors.len(),
        1,
        "expected exactly one Err in the stream, got {}: {items:?}",
        errors.len()
    );
    clone_core_error(errors[0])
}

pub fn assert_ends_after_terminal(id: &str, items: &[Result<Event, CoreError>]) {
    let terminal = items.iter().position(|item| match item {
        Ok(Event::Answer { .. }) => true,
        Err(_) => true,
        Ok(_) => false,
    });
    match terminal {
        None => panic!("{id}: stream produced no terminal item: {items:?}"),
        Some(index) => assert_eq!(
            index,
            items.len() - 1,
            "{id}: something followed the terminal item: {items:?}"
        ),
    }
}

/// Assert the stream's shape: one terminal item, and every non-terminal item is what `prefix` says.
pub fn assert_stream(id: &str, items: &[Result<Event, CoreError>], prefix: &[Event]) {
    assert_ends_after_terminal(id, items);
    let events: Vec<Event> = items
        .iter()
        .filter_map(|item| item.as_ref().ok())
        .cloned()
        .collect();
    let (head, tail) = events.split_at(prefix.len().min(events.len()));
    assert_eq!(head, prefix, "{id}: stream items disagree: {events:?}");
    assert!(tail.is_empty(), "{id}: unexpected trailing items: {tail:?}");
}

// ---------------------------------------------------------------------------------------------
// Provider fixtures. Each owns an `Arc<Mutex<ProviderState>>`, which is both the recorder (what the
// requests were) and the script (what each round streams).
// ---------------------------------------------------------------------------------------------

/// One round's script: what `complete` returns for it, plus what it asked for.
pub struct Round {
    pub events: Vec<ProviderOutcome>,
    pub calls: usize,
}

pub enum ProviderOutcome {
    Event(ProviderEvent),
    /// The stream yields `Err` here and then ends.
    Fail(String),
    /// `Ok(None)` right here: the stream ends without ever reporting `Completed` (R20).
    Truncate,
}

pub fn ev(event: ProviderEvent) -> ProviderOutcome {
    ProviderOutcome::Event(event)
}

pub fn fail(text: &str) -> ProviderOutcome {
    ProviderOutcome::Fail(text.to_string())
}

impl Round {
    /// Deltas plus the `Completed` that reports them — an ordinary answering round.
    pub fn answered(events: Vec<ProviderOutcome>, message: Message) -> Round {
        let calls = count_calls(&message);
        let mut events = events;
        events.push(ev(ProviderEvent::Completed { message }));
        Round { events, calls }
    }

    /// A round cut off by an output limit (R3).
    pub fn truncated(events: Vec<ProviderOutcome>, message: Message) -> Round {
        assert_eq!(
            message.stop,
            Some(StopReason::Length),
            "a truncated round must report StopReason::Length"
        );
        Round::answered(events, message)
    }

    /// A round whose stream yields `Err` after `events`.
    pub fn failing(events: Vec<ProviderOutcome>) -> Round {
        Round { events, calls: 0 }
    }

    /// A round whose stream ends without a `Completed` (R19/R20).
    pub fn without_completed(events: Vec<ProviderOutcome>) -> Round {
        let mut events = events;
        events.push(ProviderOutcome::Truncate);
        Round { events, calls: 0 }
    }
}

fn count_calls(message: &Message) -> usize {
    message
        .content
        .iter()
        .filter(|block| matches!(block, ContentBlock::ToolCall(_)))
        .count()
}

#[derive(Default)]
pub struct ProviderState {
    pub requests: Vec<CompletionRequest>,
    pub started: usize,
    pub dropped: usize,
    pub threads: Vec<std::thread::ThreadId>,
    /// Test hooks, both fired exactly once so a turn keeps going afterwards.
    pub on_request: Option<Box<dyn FnMut(usize) + Send>>,
    pub on_drop: Option<Box<dyn FnMut() + Send>>,
}

/// A handle onto a provider's recorder, so a test can still read what its provider saw after the
/// provider itself has moved into the `Agent` (which is what `prompt` needs).
pub struct ProviderProbe {
    state: Arc<std::sync::Mutex<ProviderState>>,
}

impl ProviderProbe {
    pub fn requests(&self) -> Vec<CompletionRequest> {
        self.state.lock().expect("provider state").requests.clone()
    }

    pub fn started(&self) -> usize {
        self.state.lock().expect("provider state").started
    }

    pub fn dropped(&self) -> usize {
        self.state.lock().expect("provider state").dropped
    }

    pub fn threads(&self) -> Vec<std::thread::ThreadId> {
        self.state.lock().expect("provider state").threads.clone()
    }

    pub fn set_on_request<F: FnMut(usize) + Send + 'static>(&self, f: F) {
        self.state.lock().expect("provider state").on_request = Some(Box::new(f));
    }

    pub fn set_on_drop<F: FnMut() + Send + 'static>(&self, f: F) {
        self.state.lock().expect("provider state").on_drop = Some(Box::new(f));
    }
}

/// A provider that streams its scripted rounds and records every `CompletionRequest`.
///
/// It also carries the two witnesses the suite needs and cannot otherwise get:
/// the `ThreadId` of every poll (R22) and a `Drop` count for the stream core held (R21).
pub struct ScriptedProvider {
    pub state: Arc<std::sync::Mutex<ProviderState>>,
    pub rounds: Vec<Round>,
    /// Repeat the last scripted round when the script runs out (R14: a failing tool that repeats).
    pub repeat_last_forever: bool,
}

impl ScriptedProvider {
    pub fn new(rounds: Vec<Round>) -> ScriptedProvider {
        ScriptedProvider {
            state: Arc::new(std::sync::Mutex::new(ProviderState::default())),
            rounds,
            repeat_last_forever: false,
        }
    }

    /// A provider that always asks for `tool`, so the only way the turn ends is the budget (R9).
    pub fn always_asks(tool: &str) -> ScriptedProvider {
        let rounds = (0..40)
            .map(|i| {
                Round::answered(
                    vec![ev(ProviderEvent::ToolCall(raw_call(
                        &format!("call-{i}"),
                        tool,
                        json!({ "i": i }),
                    )))],
                    assistant(
                        vec![call(&format!("call-{i}"), tool, json!({ "i": i }))],
                        Some(StopReason::ToolUse),
                    ),
                )
            })
            .collect();
        ScriptedProvider::new(rounds)
    }

    /// A provider that never asks for a tool: one delta, then an answering round reporting it.
    pub fn answers(answer: &str) -> ScriptedProvider {
        ScriptedProvider::new(vec![Round::answered(
            vec![ev(ProviderEvent::Text(answer.to_string()))],
            assistant(vec![text(answer)], Some(StopReason::EndTurn)),
        )])
    }

    pub fn probe(&self) -> ProviderProbe {
        ProviderProbe {
            state: self.state.clone(),
        }
    }

    pub fn requests(&self) -> Vec<CompletionRequest> {
        let guard = self.state.lock().expect("provider state");
        guard.requests.clone()
    }

    pub fn started(&self) -> usize {
        self.state.lock().expect("provider state").started
    }

    pub fn dropped(&self) -> usize {
        self.state.lock().expect("provider state").dropped
    }

    pub fn threads(&self) -> Vec<std::thread::ThreadId> {
        self.state.lock().expect("provider state").threads.clone()
    }

    pub fn set_on_request<F: FnMut(usize) + Send + 'static>(&self, f: F) {
        self.state.lock().expect("provider state").on_request = Some(Box::new(f));
    }

    pub fn set_on_drop<F: FnMut() + Send + 'static>(&self, f: F) {
        self.state.lock().expect("provider state").on_drop = Some(Box::new(f));
    }
}

#[async_trait]
impl Provider for ScriptedProvider {
    async fn complete(
        &self,
        req: &CompletionRequest,
    ) -> Result<BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError> {
        let index = {
            let mut guard = self.state.lock().expect("provider state");
            let index = guard.started;
            guard.started += 1;
            guard.requests.push(req.clone());
            guard.threads.push(std::thread::current().id());
            if let Some(hook) = guard.on_request.as_mut() {
                hook(index);
            }
            index
        };
        let round = if index < self.rounds.len() {
            &self.rounds[index]
        } else if self.repeat_last_forever {
            self.rounds
                .last()
                .unwrap_or_else(|| panic!("provider scripted with no rounds"))
        } else {
            panic!(
                "provider scripted with {} rounds, asked for its {}",
                self.rounds.len(),
                index + 1
            );
        };
        Ok(Box::pin(ScriptedStream {
            state: self.state.clone(),
            items: round
                .events
                .iter()
                .map(|outcome| match outcome {
                    ProviderOutcome::Event(event) => Some(Ok(event.clone())),
                    ProviderOutcome::Fail(text) => Some(Err(text.clone().into())),
                    ProviderOutcome::Truncate => None,
                })
                .collect(),
            index: 0,
        }))
    }
}

pub struct ScriptedStream {
    state: Arc<std::sync::Mutex<ProviderState>>,
    items: Vec<Option<Result<ProviderEvent, BoxError>>>,
    index: usize,
}

impl futures::Stream for ScriptedStream {
    type Item = Result<ProviderEvent, BoxError>;

    fn poll_next(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> Poll<Option<Self::Item>> {
        let me = self.get_mut();
        {
            let mut guard = me.state.lock().expect("provider state");
            guard.threads.push(std::thread::current().id());
        }
        if me.index >= me.items.len() {
            return Poll::Ready(None);
        }
        let item = me.items[me.index].take();
        me.index += 1;
        Poll::Ready(item)
    }
}

impl Drop for ScriptedStream {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.dropped += 1;
            if let Some(hook) = guard.on_drop.as_mut() {
                hook();
            }
        }
    }
}

/// A provider whose first poll of every stream parks, so a test can act between a turn's first poll
/// and its first item. That gap is R24's window: the snapshot is taken on the first poll, so a
/// `set_config` landing here must not reach the turn already polled, while one landing before the
/// first poll must.
pub struct GatedProvider {
    pub state: Arc<std::sync::Mutex<ProviderState>>,
    pub gate: Arc<Gate>,
}

/// A one-shot gate: a stream parks until `release`, then streams `items` once and ends.
///
/// Deliberately *not* `futures::stream::pending()`: that one never wakes, so polling it once would
/// leave nothing to release and the parked future could not be dropped (R21's abandonment witness).
pub struct Gate {
    pub released: Arc<std::sync::Mutex<bool>>,
    pub items: Vec<ProviderOutcome>,
}

impl Gate {
    pub fn new(items: Vec<ProviderOutcome>) -> Arc<Gate> {
        Arc::new(Gate {
            released: Arc::new(std::sync::Mutex::new(false)),
            items,
        })
    }

    pub fn release(&self) {
        *self.released.lock().expect("gate") = true;
    }
}

/// Streams `items` once and then ends: a parked variant of `futures_util::stream::iter`.
struct ParkedOnce {
    released: Arc<std::sync::Mutex<bool>>,
    items: Vec<Option<Result<ProviderEvent, BoxError>>>,
    index: usize,
    woke: bool,
}

impl futures::Stream for ParkedOnce {
    type Item = Result<ProviderEvent, BoxError>;

    fn poll_next(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<Option<Self::Item>> {
        let me = self.get_mut();
        if !*me.released.lock().expect("gate") {
            // One registration per wake: `block_on`'s waker is a no-op, so without a self-wake the
            // release would never be observed. This is the harness standing in for an I/O reactor,
            // not core's behaviour.
            if !me.woke {
                me.woke = true;
                cx.waker().wake_by_ref();
            }
            return Poll::Pending;
        }
        me.woke = false;
        if me.index >= me.items.len() {
            return Poll::Ready(None);
        }
        let item = me.items[me.index].take();
        me.index += 1;
        Poll::Ready(item)
    }
}

impl GatedProvider {
    /// Every round the provider is asked for streams the same gated items (R24: one budget, many
    /// rounds — the drain side needs the later rounds to answer too).
    pub fn new(gate: Arc<Gate>) -> GatedProvider {
        GatedProvider {
            state: Arc::new(std::sync::Mutex::new(ProviderState::default())),
            gate,
        }
    }

    pub fn probe(&self) -> ProviderProbe {
        ProviderProbe {
            state: self.state.clone(),
        }
    }

    pub fn started(&self) -> usize {
        self.state.lock().expect("provider state").started
    }

    pub fn requests(&self) -> Vec<CompletionRequest> {
        let guard = self.state.lock().expect("provider state");
        guard.requests.clone()
    }
}

#[async_trait]
impl Provider for GatedProvider {
    async fn complete(
        &self,
        req: &CompletionRequest,
    ) -> Result<BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError> {
        {
            let mut guard = self.state.lock().expect("provider state");
            guard.started += 1;
            guard.requests.push(req.clone());
        }
        Ok(Box::pin(ParkedOnce {
            released: self.gate.released.clone(),
            items: self
                .gate
                .items
                .iter()
                .map(|outcome| match outcome {
                    ProviderOutcome::Event(event) => Some(Ok(event.clone())),
                    ProviderOutcome::Fail(text) => Some(Err(text.clone().into())),
                    ProviderOutcome::Truncate => None,
                })
                .collect(),
            index: 0,
            woke: false,
        }))
    }
}

// ---------------------------------------------------------------------------------------------
// Tool fixtures
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Default)]
pub struct Log(Arc<std::sync::Mutex<Vec<String>>>);

impl Log {
    pub fn new() -> Log {
        Log::default()
    }

    pub fn push(&self, entry: String) {
        self.0.lock().expect("log").push(entry);
    }

    pub fn entries(&self) -> Vec<String> {
        self.0.lock().expect("log").clone()
    }
}

/// A tool that appends `start` on its first poll, parks once with an immediate wake-up, then
/// appends `end`. R3's concurrency witness: serial dispatch appends both markers of one call before
/// the other call appends anything, so `start,start,end,end` proves overlap.
pub struct OverlapTool {
    pub name: String,
    pub log: Log,
    pub pending: Arc<std::sync::Mutex<usize>>,
    pub threads: Arc<std::sync::Mutex<Vec<std::thread::ThreadId>>>,
}

impl OverlapTool {
    /// Both halves of the pair share one `pending` count and one `log`.
    pub fn pair(name: &str, log: &Log, pending: usize) -> [Arc<OverlapTool>; 2] {
        let shared = Arc::new(std::sync::Mutex::new(pending));
        let threads = Arc::new(std::sync::Mutex::new(Vec::new()));
        [
            Arc::new(OverlapTool {
                name: name.to_string(),
                log: log.clone(),
                pending: shared.clone(),
                threads: threads.clone(),
            }),
            Arc::new(OverlapTool {
                name: name.to_string(),
                log: log.clone(),
                pending: shared,
                threads,
            }),
        ]
    }
}

#[async_trait]
impl Tool for OverlapTool {
    fn spec(&self) -> ToolSpec {
        spec(&self.name)
    }

    async fn call(&self, _args: &Value) -> Result<String, BoxError> {
        // Per call, not per tool: the markers bracket one dispatch.
        let mut announced = false;
        std::future::poll_fn(|cx| {
            self.threads
                .lock()
                .expect("threads")
                .push(std::thread::current().id());
            if !announced {
                announced = true;
                self.log.push("start".to_string());
            }
            let mut pending = self.pending.lock().expect("pending");
            if *pending > 0 {
                *pending -= 1;
                drop(pending);
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            drop(pending);
            self.log.push("end".to_string());
            Poll::Ready(Ok(format!("{}: done", self.name)))
        })
        .await
    }
}

/// A tool that appends `start`/`end` around an *await point* rather than around polls, and parks
/// until a counter releases it. R3's order witness: the two calls overlap, the second finishes
/// first, and the results must still arrive first-then-second. The shared counter is what makes
/// serial dispatch deadlock instead of silently ordering correctly.
pub struct YieldTool {
    pub name: String,
    pub log: Log,
    /// How many polls this call parks for before it completes.
    pub parks: usize,
    pub threads: Arc<std::sync::Mutex<Vec<std::thread::ThreadId>>>,
}

impl YieldTool {
    /// A pair whose *second* call finishes first: it parks fewer times than the first. Serial
    /// dispatch still finishes them in call order, so the pair only witnesses the ordering rule when
    /// the two really do run together — which the log check in the test confirms.
    pub fn reversed_pair(name: &str, log: &Log) -> [Arc<YieldTool>; 2] {
        let threads = Arc::new(std::sync::Mutex::new(Vec::new()));
        [
            Arc::new(YieldTool {
                name: format!("{name}-first"),
                log: log.clone(),
                parks: 4,
                threads: threads.clone(),
            }),
            Arc::new(YieldTool {
                name: format!("{name}-second"),
                log: log.clone(),
                parks: 1,
                threads,
            }),
        ]
    }
}

#[async_trait]
impl Tool for YieldTool {
    fn spec(&self) -> ToolSpec {
        spec(&self.name)
    }

    async fn call(&self, _args: &Value) -> Result<String, BoxError> {
        self.log.push(format!("{}: start", self.name));
        let mut remaining = self.parks;
        std::future::poll_fn(|cx| {
            self.threads
                .lock()
                .expect("threads")
                .push(std::thread::current().id());
            if remaining == 0 {
                return Poll::Ready(());
            }
            remaining -= 1;
            cx.waker().wake_by_ref();
            Poll::Pending
        })
        .await;
        self.log.push(format!("{}: end", self.name));
        Ok(format!("{}: done", self.name))
    }
}

/// A tool that records the `args` value it was handed and answers `ok(<args>)`.
pub struct EchoTool {
    pub name: String,
    pub seen: Arc<std::sync::Mutex<Vec<Value>>>,
    pub threads: Arc<std::sync::Mutex<Vec<std::thread::ThreadId>>>,
}

impl EchoTool {
    pub fn new(name: &str) -> (Arc<EchoTool>, Arc<std::sync::Mutex<Vec<Value>>>) {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        (
            Arc::new(EchoTool {
                name: name.to_string(),
                seen: seen.clone(),
                threads: Arc::new(std::sync::Mutex::new(Vec::new())),
            }),
            seen,
        )
    }

    pub fn seen(&self) -> Vec<Value> {
        self.seen.lock().expect("seen").clone()
    }
}

#[async_trait]
impl Tool for EchoTool {
    fn spec(&self) -> ToolSpec {
        spec(&self.name)
    }

    async fn call(&self, args: &Value) -> Result<String, BoxError> {
        self.threads
            .lock()
            .expect("threads")
            .push(std::thread::current().id());
        self.seen.lock().expect("seen").push(args.clone());
        Ok(format!("ok({})", args))
    }
}

/// A tool that records the `args` of every call it is entered with, then parks the number of times
/// *those args* name before answering `ok(<args>)`.
///
/// The schedule comes from the call, not from the registration, so ONE tool can carry two calls that
/// finish in the opposite order from the calls themselves. `YieldTool::reversed_pair` needs two
/// registrations to get that asymmetry, and R26 registers exactly one tool — with one registration,
/// every fixture whose parks live on `self` parks both calls equally, and then a dispatcher that
/// appended results as calls completed would store them in call order by accident and pass. The
/// caller's R26 test is what puts this to use: one registration, entered twice.
pub struct ScheduledTool {
    pub name: String,
    pub seen: Arc<std::sync::Mutex<Vec<Value>>>,
}

impl ScheduledTool {
    pub fn new(name: &str) -> (Arc<ScheduledTool>, Arc<std::sync::Mutex<Vec<Value>>>) {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        (
            Arc::new(ScheduledTool {
                name: name.to_string(),
                seen: seen.clone(),
            }),
            seen,
        )
    }

    /// The result content a call carrying `args` must produce. Spelled once so a test compares the
    /// *pairing* of call to result rather than re-deriving this format at each assertion.
    pub fn answered(args: &Value) -> String {
        format!("ok({args})")
    }
}

#[async_trait]
impl Tool for ScheduledTool {
    fn spec(&self) -> ToolSpec {
        spec(&self.name)
    }

    async fn call(&self, args: &Value) -> Result<String, BoxError> {
        // Recorded on entry, before the parks: the count is "how many times was this registration
        // entered", which is R26's first claim.
        self.seen.lock().expect("seen").push(args.clone());
        let mut remaining = args
            .get("parks")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        std::future::poll_fn(|cx| {
            if remaining == 0 {
                return Poll::Ready(());
            }
            remaining -= 1;
            cx.waker().wake_by_ref();
            Poll::Pending
        })
        .await;
        Ok(Self::answered(args))
    }
}

/// A tool whose `spec().name` is `name` but which reports a different identity in the fields that
/// distinguish it, for R6's two registrations under one name.
pub struct NamedTool {
    pub name: String,
    pub tag: String,
}

impl NamedTool {
    pub fn new(name: &str, tag: &str) -> Arc<NamedTool> {
        Arc::new(NamedTool {
            name: name.to_string(),
            tag: tag.to_string(),
        })
    }
}

#[async_trait]
impl Tool for NamedTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name.clone(),
            description: format!("tag {}", self.tag),
            parameters: json!({ "tag": self.tag }),
        }
    }

    async fn call(&self, _args: &Value) -> Result<String, BoxError> {
        Ok(self.tag.clone())
    }
}

/// A tool that always fails, carrying `text` as its error (R8).
pub struct FailTool {
    pub name: String,
    pub message: String,
}

impl FailTool {
    pub fn new(name: &str, message: &str) -> Arc<FailTool> {
        Arc::new(FailTool {
            name: name.to_string(),
            message: message.to_string(),
        })
    }
}

#[async_trait]
impl Tool for FailTool {
    fn spec(&self) -> ToolSpec {
        spec(&self.name)
    }

    async fn call(&self, _args: &Value) -> Result<String, BoxError> {
        Err(self.message.clone().into())
    }
}

/// A tool that records every invocation, for "no registered tool is invoked" assertions.
pub struct SpyTool {
    pub name: String,
    pub hits: Arc<std::sync::Mutex<usize>>,
}

impl SpyTool {
    pub fn new(name: &str) -> (Arc<SpyTool>, Arc<std::sync::Mutex<usize>>) {
        let hits = Arc::new(std::sync::Mutex::new(0usize));
        (
            Arc::new(SpyTool {
                name: name.to_string(),
                hits: hits.clone(),
            }),
            hits,
        )
    }
}

#[async_trait]
impl Tool for SpyTool {
    fn spec(&self) -> ToolSpec {
        spec(&self.name)
    }

    async fn call(&self, _args: &Value) -> Result<String, BoxError> {
        *self.hits.lock().expect("hits") += 1;
        Ok("hit".to_string())
    }
}

/// Assert a dispatch log where two calls each appended `start` on their first poll and `end` when
/// they finished: both starts precede the first end, and the two ends read `first_end` then
/// `second_end`. A serial dispatcher puts one call's end before the other's start.
pub fn assert_interleaved(log: &[String], first_end: &str, second_end: &str) {
    let starts = log.iter().filter(|entry| entry.ends_with("start")).count();
    let ends = log.iter().filter(|entry| entry.ends_with("end")).count();
    assert_eq!(
        (starts, ends),
        (2, 2),
        "expected two starts and two ends, got {log:?}"
    );
    let first = log
        .iter()
        .position(|entry| entry.ends_with("end"))
        .expect("no end in the log");
    assert_eq!(
        log[..first]
            .iter()
            .filter(|entry| entry.ends_with("start"))
            .count(),
        2,
        "both calls must be started before either finishes: {log:?}"
    );
    let ended: Vec<&str> = log
        .iter()
        .filter(|entry| entry.ends_with("end"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        ended,
        vec![first_end, second_end],
        "unexpected completion order: {log:?}"
    );
}

/// Wrap a plain tool as `Arc<dyn Tool>` for `Agent::tools`.
pub fn tool<T: Tool + 'static>(value: T) -> Arc<dyn Tool> {
    Arc::new(value)
}

// ---------------------------------------------------------------------------------------------
// SessionStore fixture
// ---------------------------------------------------------------------------------------------

/// A store that delegates to `MemoryStore` and fails the calls a test names.
///
/// `append` refuses *before* delegating: the trait promises an `Err` leaves the session exactly as
/// it was, and a fake that pushed and then failed would show a stored message with no event, which
/// is R19's failure mode reported for the wrong reason.
pub struct FailingStore {
    pub inner: MemoryStore,
    pub fail_append_at: Vec<usize>,
    pub fail_messages_at: Vec<usize>,
    pub appends: Arc<std::sync::Mutex<Vec<(String, Message)>>>,
    pub reads: Arc<std::sync::Mutex<usize>>,
}

impl FailingStore {
    pub fn new() -> FailingStore {
        FailingStore {
            inner: MemoryStore::default(),
            fail_append_at: Vec::new(),
            fail_messages_at: Vec::new(),
            appends: Arc::new(std::sync::Mutex::new(Vec::new())),
            reads: Arc::new(std::sync::Mutex::new(0usize)),
        }
    }

    /// Fail the *n*th `append` call (0-based), across every session.
    pub fn fail_append(mut self, at: impl IntoIterator<Item = usize>) -> FailingStore {
        self.fail_append_at = at.into_iter().collect();
        self
    }

    pub fn fail_messages(mut self, at: impl IntoIterator<Item = usize>) -> FailingStore {
        self.fail_messages_at = at.into_iter().collect();
        self
    }

    pub fn recorded(&self) -> Vec<(String, Message)> {
        self.appends.lock().expect("appends").clone()
    }

    pub fn read_count(&self) -> usize {
        *self.reads.lock().expect("reads")
    }
}

impl Default for FailingStore {
    fn default() -> FailingStore {
        FailingStore::new()
    }
}

// The lock guards are taken with `map_err` rather than `expect` because `unwrap_in_result` is not
// test-aware (see `clippy.toml`): it fires on a test fixture whose job is to hand `BoxError` back to
// core, and `BoxError` is the channel the trait already uses for "this store call failed". The whole
// point of those `expect`s was to say *which* lock, so the propagated text names it too. No test
// poisons these private locks, so the path is unreachable for the suite either way.
impl SessionStore for FailingStore {
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError> {
        let index = {
            let mut guard = self
                .appends
                .lock()
                .map_err(|poison| format!("FailingStore appends lock poisoned: {poison:?}"))?;
            let index = guard.len();
            // Record the attempt, not a success: nothing is delegated on a refused call.
            guard.push((session.to_string(), message.clone()));
            index
        };
        if self.fail_append_at.contains(&index) {
            return Err(format!("append {index} refused by test").into());
        }
        self.inner.append(session, message)
    }

    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError> {
        let index = {
            let mut guard = self
                .reads
                .lock()
                .map_err(|poison| format!("FailingStore reads lock poisoned: {poison:?}"))?;
            let index = *guard;
            *guard += 1;
            index
        };
        if self.fail_messages_at.contains(&index) {
            return Err(format!("read {index} refused by test").into());
        }
        self.inner.messages(session)
    }
}

/// A `SessionStore` whose transcript lives behind a cloneable handle, so a test can read *the very
/// store the agent owns* from inside a provider callback.
///
/// Why the handle is an `Arc` inside the impl rather than a second handle on the outer lock:
/// `Agent::new` takes `S` by value and `Agent::store` is `Mutex<S>`, not `Arc<Mutex<S>>`, so a test
/// cannot obtain a second handle on core's lock — the only way to share a store with anything is for
/// the store itself to keep its state behind an `Arc`. That is also what makes reading it from
/// inside `Provider::complete` safe against *any* implementation: no guard from this store escapes
/// `append`/`messages`, so the inner mutex is never held across an `await`, and a read through
/// `StoreView` cannot block or deadlock whether or not core holds its `Mutex<S>` guard across the
/// provider call. The view observes the transcript, not core's locking.
///
/// This is the fixture R5 needs: "`CompletionRequest.messages` is exactly `store.messages(session)`
/// at that moment" is a claim about an instant, and the instant is the provider call, not the end of
/// the turn. Reading the store after draining shows the turn's final state, which has grown.
pub struct SharedStore {
    sessions: Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<Message>>>>,
}

/// The other half of `SharedStore`: same state, readable without the agent.
#[derive(Clone)]
pub struct StoreView {
    sessions: Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<Message>>>>,
}

impl SharedStore {
    pub fn new() -> SharedStore {
        SharedStore {
            sessions: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        }
    }

    /// Cut a handle onto this store. Clone it into whatever must observe the transcript — a provider
    /// hook, or the test itself — before handing the store to `Agent::new`.
    pub fn view(&self) -> StoreView {
        StoreView {
            sessions: self.sessions.clone(),
        }
    }
}

impl Default for SharedStore {
    fn default() -> SharedStore {
        SharedStore::new()
    }
}

// Same poison handling as `FailingStore`'s impl above.
impl SessionStore for SharedStore {
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError> {
        self.sessions
            .lock()
            .map_err(|poison| format!("SharedStore lock poisoned: {poison:?}"))?
            .entry(session.to_string())
            .or_default()
            .push(message.clone());
        Ok(())
    }

    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError> {
        Ok(self
            .sessions
            .lock()
            .map_err(|poison| format!("SharedStore lock poisoned: {poison:?}"))?
            .get(session)
            .cloned()
            .unwrap_or_default())
    }
}

impl StoreView {
    /// `SessionStore::messages` on the store this view was cut from. An `Err` here would be a
    /// fixture bug — this store never fails — so it is unwrapped to keep the assertions readable.
    pub fn messages(&self, session: &str) -> Vec<Message> {
        self.sessions
            .lock()
            .expect("shared store view")
            .get(session)
            .cloned()
            .unwrap_or_default()
    }
}

/// A `SessionStore` with a second handle that can *write*, for the one thing a read-only view cannot
/// witness: R5's "`CompletionRequest.messages` is exactly `store.messages(session)` at that moment"
/// is a claim about the store, so it has to be shown to hold for a message that arrived through the
/// store and not through the loop. `StoreView` is deliberately not reused for this — its name and doc
/// promise read-only observation, and giving it an `append` would let a fixture write where the test
/// means to say *a consumer* wrote.
///
/// Same locking shape as `SharedStore`, and for the same reason: the state sits behind an `Arc` inside
/// the impl (`Agent::new` takes `S` by value and `Agent::store` is `Mutex<S>`, so the store itself is
/// the only place a second handle can live), and no guard escapes `append`/`messages`. That is what
/// lets a test append from the consumer's side while the turn is parked between two polls without
/// deadlock, whichever way core takes its `Mutex<S>`.
pub struct ExternalStore {
    sessions: Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<Message>>>>,
}

/// The consumer's half of [`ExternalStore`]: a `SessionStore`-shaped handle that survives
/// `Agent::new` taking the store by value.
#[derive(Clone)]
pub struct StoreHandle {
    sessions: Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<Message>>>>,
}

impl ExternalStore {
    pub fn new() -> ExternalStore {
        ExternalStore {
            sessions: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        }
    }

    /// Cut the consumer-side handle before handing the store to `Agent::new`.
    pub fn handle(&self) -> StoreHandle {
        StoreHandle {
            sessions: self.sessions.clone(),
        }
    }
}

impl Default for ExternalStore {
    fn default() -> ExternalStore {
        ExternalStore::new()
    }
}

// Poison handling as in the other store fixtures: the `BoxError` the trait already carries is the
// honest channel for "this store call failed", and `unwrap_in_result` is not test-aware.
impl SessionStore for ExternalStore {
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError> {
        StoreHandle {
            sessions: self.sessions.clone(),
        }
        .append(session, message)
    }

    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError> {
        StoreHandle {
            sessions: self.sessions.clone(),
        }
        .read(session)
    }
}

impl StoreHandle {
    /// Append from outside the turn, as any writer on the same store would. `Result` rather than
    /// panicking so a test can assert the append was accepted by the store the agent holds.
    pub fn append(&self, session: &str, message: &Message) -> Result<(), BoxError> {
        self.sessions
            .lock()
            .map_err(|poison| format!("ExternalStore lock poisoned: {poison:?}"))?
            .entry(session.to_string())
            .or_default()
            .push(message.clone());
        Ok(())
    }

    /// The transcript as the store holds it right now, read without the agent's lock.
    pub fn read(&self, session: &str) -> Result<Vec<Message>, BoxError> {
        Ok(self
            .sessions
            .lock()
            .map_err(|poison| format!("ExternalStore lock poisoned: {poison:?}"))?
            .get(session)
            .cloned()
            .unwrap_or_default())
    }
}

// ---------------------------------------------------------------------------------------------
// Construction
// ---------------------------------------------------------------------------------------------

/// Registering means pushing onto `Agent::tools` before the agent goes into its `Arc` (R6): there is
/// no `register` method on the surface, so this is the only registration path the tests may use.
/// Named `build_agent` rather than `agent` so a test may build two agents in one function.
pub fn build_agent<P: Provider + 'static, S: SessionStore + Send + 'static>(
    provider: P,
    store: S,
    max_calls: u32,
    tools: Vec<Arc<dyn Tool>>,
) -> Arc<Agent<P, S>> {
    let mut built = Agent::new(provider, store, Config::new(max_calls));
    built.tools = tools;
    Arc::new(built)
}

pub const SESSION: &str = "s";
