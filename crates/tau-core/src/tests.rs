//! Unit tests for what the acceptance suite cannot see from outside the crate: the turn's stream
//! driver, the concurrent dispatch step, the store's lock handling, and the small texts core authors
//! itself. Each one is a claim that goes red if the machinery is changed in the way the requirement
//! forbids — a `for`-loop dispatcher, a body built eagerly inside `prompt`, an `unwrap()` on a
//! poisoned lock, a provider stream polled past its `Completed`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread::ThreadId;

use futures_core::Stream;
use serde_json::{Value, json};

use crate::model::{
    BoxError, CompletionRequest, ContentBlock, Event, Message, ProviderEvent, Role, StopReason,
    ToolCall, ToolSpec,
};
use crate::stream::{Job, ProviderStream, dispatch_all, turn_stream};
use crate::turn::{answer_text, call_blocks, is_truncated, partial_message};
use crate::{
    Agent, Config, CoreError, DEFAULT_MAX_CALLS, MemoryStore, Provider, SessionStore, Tool,
};

// ---------------------------------------------------------------------------------------------
// Harness: a no-op waker, so "the body did not run" reads as `Pending` instead of as a park
// ---------------------------------------------------------------------------------------------

fn waker() -> Waker {
    // A waker that does nothing, so a `Pending` poll stays pending until the test polls again
    // rather than parking the thread.
    Waker::noop().clone()
}

fn poll_once<F: Future + Unpin>(future: &mut F) -> Poll<F::Output> {
    let waker = waker();
    let mut cx = Context::from_waker(&waker);
    Pin::new(future).poll(&mut cx)
}

/// Drive to completion on the current thread. The no-op waker is enough for the fixtures here, which
/// wake themselves; a turn whose provider parks forever would spin, and none does.
fn drive<F>(future: impl Future<Output = F>) -> F {
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(value) = poll_once(&mut future) {
            return value;
        }
    }
}

/// `Poll::Ready(None)` for the stream assertions, where the item type has no `PartialEq` because
/// `CoreError` wraps a `dyn Error`.
fn ended<T>(poll: &Poll<Option<T>>) -> bool {
    matches!(poll, Poll::Ready(None))
}

fn poll_stream<S: Stream + Unpin>(stream: &mut S) -> Poll<Option<S::Item>> {
    let waker = waker();
    let mut cx = Context::from_waker(&waker);
    Pin::new(stream).poll_next(&mut cx)
}

fn drain(
    stream: crate::BoxStream<'static, Result<Event, CoreError>>,
) -> Vec<Result<Event, CoreError>> {
    let mut stream = stream;
    let mut items = Vec::new();
    loop {
        match poll_stream(&mut stream) {
            Poll::Ready(Some(item)) => items.push(item),
            Poll::Ready(None) => return items,
            Poll::Pending => continue,
        }
    }
}

fn texts(items: &[Result<Event, CoreError>]) -> Vec<String> {
    items
        .iter()
        .map(|item| match item {
            Ok(event) => format!("{event:?}"),
            Err(error) => format!("Err({error})"),
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

/// One scripted step of a provider stream.
#[derive(Clone)]
enum Step {
    Event(ProviderEvent),
    /// The stream yields `Err` here, then ends.
    Fail(&'static str),
    /// `Ok(None)`: the stream ends without ever reporting `Completed` (R20).
    End,
}

fn text_delta(text: &str) -> Step {
    Step::Event(ProviderEvent::Text(text.to_string()))
}

fn completed(message: Message) -> Step {
    Step::Event(ProviderEvent::Completed { message })
}

#[derive(Default)]
struct FakeState {
    requests: Vec<CompletionRequest>,
    started: usize,
    /// Every poll of every stream this provider handed out, counted (R19's "stops at Completed").
    polled: usize,
    threads: Vec<ThreadId>,
}

/// A provider that streams its script and records every request, on a handle the test keeps.
struct Scripted {
    state: Arc<Mutex<FakeState>>,
    rounds: Vec<Vec<Step>>,
}

/// Read a scripted provider's recorder without the provider.
struct Probe {
    state: Arc<Mutex<FakeState>>,
}

impl Probe {
    fn requests(&self) -> Vec<CompletionRequest> {
        self.state.lock().unwrap().requests.clone()
    }
    fn started(&self) -> usize {
        self.state.lock().unwrap().started
    }
    fn polled(&self) -> usize {
        self.state.lock().unwrap().polled
    }
    fn threads(&self) -> Vec<ThreadId> {
        self.state.lock().unwrap().threads.clone()
    }
}

impl Scripted {
    fn new(rounds: Vec<Vec<Step>>) -> (Scripted, Probe) {
        let state = Arc::new(Mutex::new(FakeState::default()));
        (
            Scripted {
                state: state.clone(),
                rounds,
            },
            Probe { state },
        )
    }

    /// One round: a delta, then the answer.
    fn answering(answer: &str) -> (Scripted, Probe) {
        Scripted::new(vec![vec![
            text_delta(answer),
            completed(assistant(vec![text(answer)], Some(StopReason::EndTurn))),
        ]])
    }
}

#[crate::async_trait]
impl Provider for Scripted {
    async fn complete(
        &self,
        req: &CompletionRequest,
    ) -> Result<crate::BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError> {
        let index = {
            let mut state = self.state.lock().unwrap();
            state.started += 1;
            state.requests.push(req.clone());
            state.threads.push(std::thread::current().id());
            state.started - 1
        };
        let steps = self
            .rounds
            .get(index)
            .cloned()
            .expect("provider asked past its script");
        let items: Vec<Option<Result<ProviderEvent, BoxError>>> = steps
            .into_iter()
            .map(|step| match step {
                Step::Event(event) => Some(Ok(event.clone())),
                Step::Fail(message) => Some(Err((*message).into())),
                Step::End => None,
            })
            .collect();
        Ok(Box::pin(Counted {
            state: self.state.clone(),
            items,
            next: 0,
        }))
    }
}

struct Counted {
    state: Arc<Mutex<FakeState>>,
    items: Vec<Option<Result<ProviderEvent, BoxError>>>,
    next: usize,
}

impl Stream for Counted {
    type Item = Result<ProviderEvent, BoxError>;

    fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let me = self.get_mut();
        me.state.lock().unwrap().polled += 1;
        me.state
            .lock()
            .unwrap()
            .threads
            .push(std::thread::current().id());
        if me.next >= me.items.len() {
            return Poll::Ready(None);
        }
        let item = me.items[me.next].take();
        me.next += 1;
        Poll::Ready(item)
    }
}

/// A provider whose stream parks forever, so a turn can be parked mid-round by the test.
#[derive(Default)]
struct Parking;

#[crate::async_trait]
impl Provider for Parking {
    async fn complete(
        &self,
        _req: &CompletionRequest,
    ) -> Result<crate::BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError> {
        struct Park;
        impl Stream for Park {
            type Item = Result<ProviderEvent, BoxError>;
            fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
                Poll::Pending
            }
        }
        Ok(Box::pin(Park))
    }
}

fn assistant(content: Vec<ContentBlock>, stop: Option<StopReason>) -> Message {
    Message {
        role: Role::Assistant,
        content,
        tool_call_id: None,
        stop,
    }
}

fn user(text: &str) -> Message {
    Message {
        role: Role::User,
        content: vec![ContentBlock::Text(text.to_string())],
        tool_call_id: None,
        stop: None,
    }
}

fn tool_result(id: &str, content: &str) -> Message {
    Message {
        role: Role::Tool,
        content: vec![ContentBlock::Text(content.to_string())],
        tool_call_id: Some(id.to_string()),
        stop: None,
    }
}

fn text(s: &str) -> ContentBlock {
    ContentBlock::Text(s.to_string())
}

fn call(id: &str, name: &str, args: Value) -> ContentBlock {
    ContentBlock::ToolCall(ToolCall {
        id: id.to_string(),
        name: name.to_string(),
        args,
    })
}

/// A tool that records the `args` of every entry and answers `ok(<args>)`.
struct Recorder {
    name: &'static str,
    seen: Arc<Mutex<Vec<Value>>>,
    threads: Arc<Mutex<Vec<ThreadId>>>,
}

impl Recorder {
    fn new(name: &'static str) -> (Arc<Recorder>, Arc<Mutex<Vec<Value>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        (
            Arc::new(Recorder {
                name,
                seen: seen.clone(),
                threads: Arc::new(Mutex::new(Vec::new())),
            }),
            seen,
        )
    }
}

#[crate::async_trait]
impl Tool for Recorder {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name.to_string(),
            description: format!("{} description", self.name),
            parameters: json!({"type": "object"}),
        }
    }

    async fn call(&self, args: &Value) -> Result<String, BoxError> {
        self.threads
            .lock()
            .unwrap()
            .push(std::thread::current().id());
        self.seen.lock().unwrap().push(args.clone());
        Ok(format!("ok({args})"))
    }
}

/// A tool that brackets each entry with `name: start` / `name: end` in a shared log, and parks the
/// number of times *those args* name. Scheduling the parks from the call rather than from the
/// registration is what lets ONE registration carry two calls that finish in the opposite order
/// from the calls themselves — the shape R3's ordering claim and R26's one-tool claim both need.
struct Scheduled {
    name: &'static str,
    log: Arc<Mutex<Vec<String>>>,
}

impl Scheduled {
    fn new(name: &'static str, log: Arc<Mutex<Vec<String>>>) -> Arc<Scheduled> {
        Arc::new(Scheduled { name, log })
    }

    fn parks_of(args: &Value) -> u64 {
        args.get("parks").and_then(Value::as_u64).unwrap_or(0)
    }
}

#[crate::async_trait]
impl Tool for Scheduled {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name.to_string(),
            description: String::new(),
            parameters: json!({}),
        }
    }

    async fn call(&self, args: &Value) -> Result<String, BoxError> {
        self.log
            .lock()
            .unwrap()
            .push(format!("{}: start", self.name));
        let mut remaining = Scheduled::parks_of(args);
        std::future::poll_fn(move |cx| {
            if remaining == 0 {
                return Poll::Ready(());
            }
            remaining -= 1;
            cx.waker().wake_by_ref();
            Poll::Pending
        })
        .await;
        self.log.lock().unwrap().push(format!("{}: end", self.name));
        Ok(format!("{}: done", self.name))
    }
}

/// A store that refuses the calls a test names, and delegates the rest — and that refuses *before*
/// delegating, because the trait promises an `Err` leaves the session unchanged.
struct Failing {
    inner: MemoryStore,
    fail_append_at: Vec<usize>,
    fail_messages_at: Vec<usize>,
    appends: usize,
    reads: std::sync::atomic::AtomicUsize,
}

impl Failing {
    fn new() -> Failing {
        Failing {
            inner: MemoryStore::default(),
            fail_append_at: Vec::new(),
            fail_messages_at: Vec::new(),
            appends: 0,
            reads: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

impl SessionStore for Failing {
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError> {
        let index = self.appends;
        self.appends += 1;
        if self.fail_append_at.contains(&index) {
            return Err(format!("append {index} refused").into());
        }
        self.inner.append(session, message)
    }

    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError> {
        let index = self.reads.fetch_add(1, Ordering::SeqCst);
        if self.fail_messages_at.contains(&index) {
            return Err(format!("read {index} refused").into());
        }
        self.inner.messages(session)
    }
}

/// Read a live agent's transcript through the store's own `SessionStore` impl. Deliberately a test
/// helper and not a method on `Agent`: the surface the spec declares is the surface core ships.
fn transcript<P: Provider, S: SessionStore>(
    agent: &Arc<Agent<P, S>>,
    session: &str,
) -> Vec<Message> {
    let guard = agent
        .store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.messages(session).expect("read the transcript")
}

fn agent<P: Provider + 'static, S: SessionStore + Send + 'static>(
    provider: P,
    store: S,
    max_calls: u32,
    tools: Vec<Arc<dyn Tool>>,
) -> Arc<Agent<P, S>> {
    let mut built = Agent::new(provider, store, Config::new(max_calls));
    built.tools = tools;
    Arc::new(built)
}

// ---------------------------------------------------------------------------------------------
// The texts and the small pure helpers
// ---------------------------------------------------------------------------------------------

#[test]
fn core_writes_the_truncation_and_no_completed_texts_verbatim() {
    // Both are compared by exact text in a requirement, and both reach a consumer through a
    // `Display` string: the result content for the first, `CoreError::Provider`'s source for the
    // second, which has no provider error behind it.
    assert_eq!(
        crate::TRUNCATED_ANSWER,
        "truncated answer: tool call not executed"
    );
    assert_eq!(
        crate::NO_COMPLETED,
        "provider stream ended without a completed message"
    );
}

#[test]
fn every_core_error_variant_renders_distinct_non_empty_text() {
    let errors = [
        CoreError::Provider("offline".into()),
        CoreError::Storage("disk".into()),
        CoreError::LimitReached { calls: 3 },
    ];
    let rendered: Vec<String> = errors.iter().map(ToString::to_string).collect();
    for line in &rendered {
        assert!(
            !line.is_empty(),
            "a variant rendered empty text: {rendered:?}"
        );
    }
    assert_eq!(rendered[0], "provider: offline");
    assert_eq!(rendered[1], "session store: disk");
    assert_eq!(rendered[2], "provider call limit reached after 3 calls");
    assert_eq!(
        std::error::Error::source(&errors[0]).map(|s| s.to_string()),
        Some("offline".into()),
        "the wrapped error is the provider's own"
    );
    assert_eq!(
        std::error::Error::source(&errors[1]).map(|s| s.to_string()),
        Some("disk".into())
    );
    assert!(
        std::error::Error::source(&errors[2]).is_none(),
        "a budget has nothing wrapped in it"
    );
}

#[test]
fn call_ids_above_two_pow_53_keep_their_digits_through_the_loop() {
    // The dependency decision, pinned. Without `arbitrary_precision`, `Value` routes an integer that
    // does not fit `u64` through `f64` — measured on this toolchain, `18446744073709551617` becomes
    // `1.8446744073709552e+19` — so the id the provider reported and the id core answers differ in
    // digits nobody reads. Parsed from text, so no literal coercion in the test can hide the loss.
    let raw = r#"{"id": 18446744073709551617}"#;
    let args: Value = serde_json::from_str(raw).expect("parse the big id");
    assert_eq!(
        args["id"].to_string(),
        "18446744073709551617",
        "Value kept every digit"
    );

    // And the same value as a round's tool arguments arrives at the registration unchanged, so the
    // `Role::Tool` result answers the id the model actually used.
    let (provider, _probe) = Scripted::new(vec![
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "echo".into(),
                args: args.clone(),
            })),
            completed(assistant(
                vec![call("c1", "echo", args.clone())],
                Some(StopReason::ToolUse),
            )),
        ],
        vec![
            text_delta("done"),
            completed(assistant(vec![text("done")], Some(StopReason::EndTurn))),
        ],
    ]);
    let (echo, seen) = Recorder::new("echo");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    drain(handle.prompt("s", "big id"));
    let answered = format!("ok({args})");
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        [args],
        "the registration got the id with its digits intact"
    );
    assert!(
        transcript(&handle, "s")
            .iter()
            .any(|message| message.content == vec![text(&answered)]),
        "the stored result carries the exact id: {:?}",
        transcript(&handle, "s")
    );
}

#[test]
fn answer_text_concatenates_text_blocks_and_ignores_everything_else() {
    // R1: `Answer.text` is the reported message's `Text` blocks concatenated — never the deltas.
    let message = assistant(
        vec![
            text("a"),
            ContentBlock::Reasoning {
                text: "hidden".into(),
                signature: Some("sig".into()),
                redacted: false,
            },
            text("b"),
            call("c1", "echo", json!({})),
            text("c"),
        ],
        None,
    );
    assert_eq!(answer_text(&message), "abc");
    assert_eq!(answer_text(&assistant(vec![], None)), String::new());
}

#[test]
fn a_blocks_reported_by_completed_are_stored_and_sent_on_again_untouched() {
    // R23 + R4. `Reasoning` with a signature is the block a provider needs back verbatim, and the
    // `ToolCall` block whose `id` the `Role::Tool` result answers. Neither is authored by core, so
    // "untouched" is only observable by watching a block leave the store and re-enter a request.
    let reasoning = ContentBlock::Reasoning {
        text: String::new(),
        signature: Some("sig-keep-me".into()),
        redacted: true,
    };
    let whole = vec![
        reasoning.clone(),
        text("working"),
        call("c1", "echo", json!({"n": 7})),
    ];
    let (provider, probe) = Scripted::new(vec![
        vec![completed(assistant(
            whole.clone(),
            Some(StopReason::ToolUse),
        ))],
        vec![
            text_delta("done"),
            completed(assistant(vec![text("done")], Some(StopReason::EndTurn))),
        ],
    ]);
    let (echo, _seen) = Recorder::new("echo");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let events = drain(handle.prompt("s", "go"));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Ok(Event::Thinking(_)))),
        "a `Completed` carries no `ProviderEvent::Thinking`, so nothing is invented from it: {events:?}"
    );

    let stored = transcript(&handle, "s");
    assert_eq!(
        stored[1].content, whole,
        "the assistant message is stored exactly as reported, signature and redacted flag included"
    );
    assert_eq!(
        stored[2],
        tool_result("c1", "ok({\"n\":7})"),
        "R4: the result answers `c1` and nothing else"
    );

    // Second request: exactly what the store held, byte-identical. The literal is written out rather
    // than built from `stored`, so a request that dropped or reordered a block fails on content.
    assert_eq!(
        probe.requests()[1].messages,
        vec![
            user("go"),
            assistant(
                vec![
                    ContentBlock::Reasoning {
                        text: String::new(),
                        signature: Some("sig-keep-me".into()),
                        redacted: true,
                    },
                    text("working"),
                    call("c1", "echo", json!({"n": 7})),
                ],
                Some(StopReason::ToolUse),
            ),
            tool_result("c1", "ok({\"n\":7})"),
        ],
        "replay is the stored transcript, so a signature a provider demands survives the round trip"
    );
}

#[test]
fn a_replayed_tool_result_keeps_its_call_id_through_a_second_round() {
    // R4 across a round boundary: two calls with ids out of alphabetical order must be answered
    // respectively, and the replayed pair must not be re-sorted or re-labelled by a later request.
    let (provider, probe) = Scripted::new(vec![
        vec![completed(assistant(
            vec![
                call("z-9", "echo", json!({"v": 9})),
                call("a-1", "echo", json!({"v": 1})),
            ],
            Some(StopReason::ToolUse),
        ))],
        vec![
            text_delta("ok"),
            completed(assistant(vec![text("ok")], Some(StopReason::EndTurn))),
        ],
    ]);
    let (echo, _seen) = Recorder::new("echo");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    drain(handle.prompt("s", "two calls"));
    let replay = &probe.requests()[1].messages;
    assert_eq!(
        replay
            .iter()
            .filter(|m| m.role == Role::Tool)
            .cloned()
            .collect::<Vec<_>>(),
        vec![
            tool_result("z-9", "ok({\"v\":9})"),
            tool_result("a-1", "ok({\"v\":1})"),
        ],
        "each result carries the id of the call it answers, in call order, unchanged"
    );
}

#[test]
fn call_blocks_are_the_rounds_calls_in_reported_order() {
    let message = assistant(
        vec![
            text("thinking out loud"),
            call("c2", "second", json!({})),
            call("c1", "first", json!({})),
        ],
        None,
    );
    let blocks = call_blocks(&message);
    let ids: Vec<&str> = blocks.iter().map(|call| call.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["c2", "c1"],
        "R3: the model's order, not a sorted one"
    );
    assert!(call_blocks(&assistant(vec![text("no calls")], None)).is_empty());
}

#[test]
fn only_a_length_round_is_truncated() {
    // R3: truncation is read from the reported stop, and `ToolUse`/`EndTurn`/`Error` are not it.
    for (stop, expected) in [
        (Some(StopReason::Length), true),
        (Some(StopReason::ToolUse), false),
        (Some(StopReason::EndTurn), false),
        (Some(StopReason::Error), false),
        (Some(StopReason::Other("max_tokens".into())), false),
        (None, false),
    ] {
        assert_eq!(
            is_truncated(&assistant(vec![], stop.clone())),
            expected,
            "stop {stop:?}"
        );
    }
}

#[test]
fn a_failed_round_records_its_arrived_text_as_one_message_with_no_blocks() {
    // R20: the partial is `vec![Text(t)]` with `stop == Error`; empty content when nothing arrived;
    // never a reasoning block and never a `ToolCall` whose result would never come.
    let partial = partial_message(Some("some arrived"));
    assert_eq!(partial.role, Role::Assistant);
    assert_eq!(partial.content, vec![text("some arrived")]);
    assert_eq!(partial.stop, Some(StopReason::Error));
    assert_eq!(partial.tool_call_id, None);
    // The two empty states are not the same state, and this is where they separate: an empty
    // concatenation came from a delta that arrived and said nothing, so it records one empty text
    // block, while `None` — no text delta at all — records no content.
    assert_eq!(partial_message(Some("")).content, vec![text("")]);
    assert_eq!(partial_message(None).content, Vec::<ContentBlock>::new());
}

// ---------------------------------------------------------------------------------------------
// dispatch_all: the concurrency and the ordering (R3, R26)
// ---------------------------------------------------------------------------------------------

fn witness(log: Arc<Mutex<Vec<String>>>, name: &str, parks: u32, value: &'static str) -> Job {
    let label = name.to_string();
    let mut announced = false;
    let mut remaining = parks;
    Box::pin(async move {
        std::future::poll_fn(move |cx| {
            if !announced {
                announced = true;
                log.lock().unwrap().push(format!("{label}: start"));
            }
            if remaining > 0 {
                remaining -= 1;
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            log.lock().unwrap().push(format!("{label}: end"));
            Poll::Ready(Ok(value.to_string()))
        })
        .await
    })
}

#[test]
fn dispatch_all_polls_every_job_before_any_of_them_finishes() {
    // The R3 witness in miniature. `for job in jobs { job.await }` logs `a: start, a: end,
    // b: start, b: end` — one call bracketed before the next is even entered.
    let log = Arc::new(Mutex::new(Vec::new()));
    let jobs = vec![
        witness(log.clone(), "a", 1, "a"),
        witness(log.clone(), "b", 1, "b"),
    ];
    let results = drive(dispatch_all(jobs));
    assert_eq!(
        log.lock().unwrap().clone(),
        vec!["a: start", "b: start", "a: end", "b: end"]
    );
    assert_eq!(
        results
            .into_iter()
            .map(|result| result.expect("ok"))
            .collect::<Vec<_>>(),
        vec!["a", "b"]
    );
}

#[test]
fn dispatch_all_reports_results_in_job_order_not_completion_order() {
    // Job 0 parks longer, so it finishes second; the vector is still job order. This is what keeps
    // the `Role::Tool` results in the order the model made its calls (R3).
    let log = Arc::new(Mutex::new(Vec::new()));
    let jobs = vec![
        witness(log.clone(), "slow", 3, "first"),
        witness(log.clone(), "fast", 1, "second"),
    ];
    let results = drive(dispatch_all(jobs));
    let entries = log.lock().unwrap().clone();
    assert!(
        entries.iter().position(|e| e == "fast: end")
            < entries.iter().position(|e| e == "slow: end"),
        "the fixture has to finish the second job first, or it proves nothing: {entries:?}"
    );
    assert_eq!(
        results
            .iter()
            .map(|result| result.as_ref().unwrap().as_str())
            .collect::<Vec<_>>(),
        vec!["first", "second"]
    );
}

#[test]
fn dispatch_all_carries_a_failing_job_without_disturbing_the_others() {
    // R8: the error comes back for its own call, and the round still answers every call.
    let failing: Job = Box::pin(async { Err::<String, BoxError>("disk on fire".into()) });
    let log = Arc::new(Mutex::new(Vec::new()));
    let results = drive(dispatch_all(vec![
        failing,
        witness(log.clone(), "ok", 0, "fine"),
    ]));
    assert_eq!(results.len(), 2);
    assert_eq!(
        results[0].as_ref().err().map(ToString::to_string),
        Some("disk on fire".into())
    );
    assert_eq!(results[1].as_ref().ok().map(String::as_str), Some("fine"));
}

#[test]
fn dispatch_all_of_nothing_reports_nothing_instead_of_hanging() {
    // A round with no calls never reaches dispatch, and if it did the stream must still terminate.
    assert!(drive(dispatch_all(Vec::new())).is_empty());
}

// ---------------------------------------------------------------------------------------------
// TurnStream: lazy, abandonable, terminating (R21, R19)
// ---------------------------------------------------------------------------------------------

#[test]
fn the_turn_body_is_not_built_until_the_stream_is_first_polled() {
    // R21 at the driver level: `prompt` runs no part of the loop, so the store sees nothing at all.
    let built = Arc::new(AtomicUsize::new(0));
    let counted = built.clone();
    let stream = turn_stream(move |_out| {
        counted.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {})
    });
    assert_eq!(built.load(Ordering::SeqCst), 0, "`prompt` must do no work");
    drop(stream);
    assert_eq!(
        built.load(Ordering::SeqCst),
        0,
        "dropping an unpolluted stream must still have done no work"
    );

    let again = built.clone();
    let mut stream = turn_stream(move |_out| {
        again.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {})
    });
    assert!(ended(&poll_stream(&mut stream)));
    assert_eq!(built.load(Ordering::SeqCst), 1, "the first poll built it");
}

#[test]
fn dropping_the_stream_runs_the_bodys_destructor_and_never_polls_it_again() {
    // R21's mechanism: the future standing in for the provider stream is dropped where it stands,
    // which is how the provider learns the turn is over.
    let polls = Arc::new(AtomicUsize::new(0));
    let dropped = Arc::new(AtomicUsize::new(0));
    let counted = polls.clone();
    let guard = Dropped(dropped.clone());
    let mut stream = turn_stream(move |_out| {
        Box::pin(async move {
            let _guard = guard;
            std::future::poll_fn(move |_| {
                counted.fetch_add(1, Ordering::SeqCst);
                Poll::<()>::Pending
            })
            .await;
        })
    });
    assert!(poll_stream(&mut stream).is_pending());
    assert!(poll_stream(&mut stream).is_pending());
    let after = polls.load(Ordering::SeqCst);
    assert!(after >= 2, "the parked body was polled {after} times");
    drop(stream);
    assert_eq!(
        dropped.load(Ordering::SeqCst),
        1,
        "the body's guard went with it"
    );
    assert_eq!(
        polls.load(Ordering::SeqCst),
        after,
        "nothing is polled after the consumer is gone"
    );
}

struct Dropped(Arc<AtomicUsize>);
impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn a_stream_that_ends_without_a_terminal_item_ends_at_none() {
    // R19: a turn ends with `Answer` or exactly one `Err`, never with silence. The loop always
    // finishes, so this pins the driver: a body that returns without one must still terminate, or a
    // consumer driving to `None` would hang.
    let mut stream = turn_stream(|_out| Box::pin(async {}));
    assert!(matches!(poll_stream(&mut stream), Poll::Ready(None)));
    assert!(
        matches!(poll_stream(&mut stream), Poll::Ready(None)),
        "and stays ended"
    );
}

#[test]
fn the_stream_hands_over_one_event_at_a_time_and_waits_for_the_consumer() {
    // Back-pressure: the loop takes no step past an event the consumer has not taken, so nothing
    // queues up behind the stream.
    let steps = Arc::new(AtomicUsize::new(0));
    let counted = steps.clone();
    let mut stream = turn_stream(move |out| {
        Box::pin(async move {
            out.emit(Event::Text("one".into())).await;
            counted.fetch_add(1, Ordering::SeqCst);
            out.emit(Event::Text("two".into())).await;
            counted.fetch_add(1, Ordering::SeqCst);
            out.finish(Ok(Event::Answer {
                text: "two".into(),
                stop: StopReason::EndTurn,
            }))
            .await;
        })
    });
    assert!(matches!(
        poll_stream(&mut stream),
        Poll::Ready(Some(Ok(Event::Text(_))))
    ));
    assert_eq!(
        steps.load(Ordering::SeqCst),
        0,
        "the loop must not proceed past an event nobody read"
    );
    let items = drain(stream);
    assert_eq!(
        texts(&items),
        vec![r#"Text("two")"#, r#"Answer { text: "two", stop: EndTurn }"#]
    );
    assert_eq!(steps.load(Ordering::SeqCst), 2);
}

#[test]
fn the_turn_stream_is_send_and_can_be_driven_from_another_thread() {
    // R22's mechanics, asserted where the type is written: `Send` on the boxed body and on the
    // returned `BoxStream`, plus a turn actually completed elsewhere.
    fn assert_send_static<S: Stream + Send + 'static>(_stream: &S) {}
    let (provider, _probe) = Scripted::answering("portable");
    let handle = agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let stream = handle.prompt("s", "move me");
    assert_send_static(&stream);
    let moved = handle.clone();
    let items = std::thread::spawn(move || drain(moved.prompt("s", "move me")))
        .join()
        .expect("driven from another thread");
    assert_eq!(
        texts(&items),
        vec![
            r#"Text("portable")"#,
            r#"Answer { text: "portable", stop: EndTurn }"#
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// ProviderStream: it stops at the report (R19)
// ---------------------------------------------------------------------------------------------

#[test]
fn provider_stream_reading_stops_at_the_completed_report() {
    let items = vec![
        Ok(ProviderEvent::Text("here".into())),
        Ok(ProviderEvent::Completed {
            message: assistant(vec![text("here")], Some(StopReason::EndTurn)),
        }),
        Err::<ProviderEvent, BoxError>("polled past Completed".into()),
    ];
    let mut stream = ProviderStream::new(futures_iter(items));
    let mut read = Vec::new();
    loop {
        let item = drive(stream.next());
        let done = matches!(item, Some(Ok(ProviderEvent::Completed { .. })));
        read.push(item);
        if done {
            break;
        }
    }
    assert_eq!(read.len(), 2, "the item past `Completed` was never read");
    assert!(matches!(read[1], Some(Ok(ProviderEvent::Completed { .. }))));
}

#[test]
fn provider_stream_reports_the_end_of_a_stream_as_none() {
    // R20: `Ok(None)` is a failed round, and the loop is the thing that decides that.
    let mut stream =
        ProviderStream::new(futures_iter(vec![Ok(ProviderEvent::Text("tail".into()))]));
    assert!(matches!(
        drive(stream.next()),
        Some(Ok(ProviderEvent::Text(_)))
    ));
    assert!(drive(stream.next()).is_none());
}

fn futures_iter(
    items: Vec<Result<ProviderEvent, BoxError>>,
) -> impl Stream<Item = Result<ProviderEvent, BoxError>> {
    struct Once(usize, Vec<Result<ProviderEvent, BoxError>>);
    impl Stream for Once {
        type Item = Result<ProviderEvent, BoxError>;
        fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
            let me = self.get_mut();
            if me.0 >= me.1.len() {
                return Poll::Ready(None);
            }
            let item =
                std::mem::replace(&mut me.1[me.0], Ok(ProviderEvent::Thinking(String::new())));
            me.0 += 1;
            Poll::Ready(Some(item))
        }
    }
    Once(0, items)
}

// ---------------------------------------------------------------------------------------------
// The store's locks (R11, R12, R25)
// ---------------------------------------------------------------------------------------------

#[test]
fn an_unseen_session_reads_empty_and_a_session_is_created_by_its_first_append() {
    // R11: no `create`, so a first turn depends on this.
    let mut store = MemoryStore::default();
    assert!(store.messages("never").unwrap().is_empty());
    store.append("seen", &user("first")).unwrap();
    assert_eq!(store.messages("seen").unwrap(), vec![user("first")]);
    assert!(store.messages("other").unwrap().is_empty());
}

#[test]
fn sessions_in_one_store_keep_their_own_messages_in_their_own_order() {
    // R12.
    let mut store = MemoryStore::default();
    store.append("b", &user("bee one")).unwrap();
    store.append("a", &user("ay")).unwrap();
    store
        .append("b", &assistant(vec![text("bee two")], None))
        .unwrap();
    assert_eq!(store.messages("a").unwrap(), vec![user("ay")]);
    assert_eq!(
        store.messages("b").unwrap(),
        vec![user("bee one"), assistant(vec![text("bee two")], None)]
    );
}

#[test]
fn a_poisoned_store_lock_still_answers_reads_and_writes() {
    // R25: poison changes nothing about what the lock guards, so the loop recovers instead of
    // panicking. Recovered *through* the public API, not by touching a guard.
    let (provider, _probe) = Scripted::answering("unbothered");
    let handle = agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    poison(&handle.store);
    assert!(handle.store.lock().is_err(), "the poison really landed");
    let items = drain(handle.prompt("s", "after the poison"));
    assert_eq!(
        texts(&items).last().map(String::as_str),
        Some(r#"Answer { text: "unbothered", stop: EndTurn }"#)
    );
    assert_eq!(
        transcript(&handle, "s"),
        vec![
            user("after the poison"),
            assistant(vec![text("unbothered")], Some(StopReason::EndTurn))
        ]
    );
}

#[test]
fn a_poisoned_config_lock_still_carries_the_budget() {
    // R25, the other lock: a poisoned `RwLock` read still hands the turn its `max_calls`, so the turn
    // ends on its budget rather than on a panic or on a third outcome.
    let asking = || {
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "echo".into(),
                args: json!({}),
            })),
            completed(assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse),
            )),
        ]
    };
    let (provider, probe) = Scripted::new(vec![asking(), asking()]);
    let (echo, seen) = Recorder::new("echo");
    let handle = agent(provider, MemoryStore::default(), 1, vec![echo]);
    poison_write(&handle.config);
    assert!(
        handle.config.read().is_err(),
        "config read still succeeds, so the write-guard panic did not poison it"
    );
    let items = drain(handle.prompt("s", "still counting"));
    assert!(
        matches!(
            items.last(),
            Some(Err(CoreError::LimitReached { calls: 1 }))
        ),
        "{items:?}"
    );
    assert_eq!(
        probe.started(),
        1,
        "the recovered budget is the one that stopped the turn"
    );
    assert_eq!(
        seen.lock().unwrap().len(),
        1,
        "and the turn still dispatched"
    );
    // Writing through the poisoned lock works too, and the next turn takes the new value.
    handle.set_config(Config::new(0));
    let items = drain(handle.prompt("s2", "next turn"));
    assert!(
        matches!(
            items.last(),
            Some(Err(CoreError::LimitReached { calls: 0 }))
        ),
        "{items:?}"
    );
    assert_eq!(
        probe.started(),
        1,
        "a zero budget asks the provider nothing"
    );
}

/// Panic on another thread while holding the `Mutex` guard, which is what actually poisons it. The
/// join's `Err` is the evidence, and each caller re-asserts the poisoned state before driving a turn.
fn poison<T: Send>(lock: &std::sync::Mutex<T>) {
    let joined = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let _guard = lock.lock().expect("store guard for poisoning");
                panic!("unit test poisoning the store guard");
            })
            .join()
    });
    assert!(
        joined.is_err(),
        "the poisoning thread returned Ok, so nothing panicked"
    );
}

/// The `RwLock` half of R25's recipe: a panicking *write* guard. A panicking *reader* does not poison
/// an `RwLock`, so a test that reached for `read()` here would find a clean lock, pass against an
/// implementation that `unwrap()`s, and prove nothing.
fn poison_write(lock: &std::sync::RwLock<Config>) {
    let joined = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let _guard = lock.write().expect("write guard for poisoning");
                panic!("unit test poisoning the config write guard");
            })
            .join()
    });
    assert!(
        joined.is_err(),
        "the poisoning thread returned Ok, so nothing panicked"
    );
}

#[test]
fn a_poisoned_config_write_guard_does_not_stop_the_next_turn() {
    let (provider, probe) = Scripted::answering("after");
    let handle = agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    poison_write(&handle.config);
    assert!(handle.config.read().is_err(), "the poison really landed");
    let items = drain(handle.prompt("s", "poisoned world"));
    assert_eq!(
        texts(&items),
        vec![
            r#"Text("after")"#,
            r#"Answer { text: "after", stop: EndTurn }"#
        ],
        "the turn yields what it would have yielded"
    );
    assert_eq!(probe.started(), 1);
}

// ---------------------------------------------------------------------------------------------
// The loop, end to end
// ---------------------------------------------------------------------------------------------

#[test]
fn a_round_with_a_call_and_end_turn_continues_while_tool_use_without_one_answers() {
    // R5: the gate is structural. Two agents, one each way.
    let (provider, probe) = Scripted::new(vec![
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "echo".into(),
                args: json!({}),
            })),
            completed(assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::EndTurn),
            )),
        ],
        vec![
            text_delta("done"),
            completed(assistant(vec![text("done")], Some(StopReason::EndTurn))),
        ],
    ]);
    let (echo, seen) = Recorder::new("echo");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    drain(handle.prompt("s", "call plus EndTurn"));
    assert_eq!(probe.started(), 2, "a round with a call block re-asks");
    assert_eq!(seen.lock().unwrap().len(), 1);

    let (provider, probe) = Scripted::new(vec![vec![
        text_delta("no calls here"),
        completed(assistant(
            vec![text("no calls here")],
            Some(StopReason::ToolUse),
        )),
    ]]);
    let (echo, seen) = Recorder::new("echo");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let items = drain(handle.prompt("s", "stop reason is not the gate"));
    assert_eq!(
        probe.started(),
        1,
        "only `ToolCall` blocks keep the loop going"
    );
    assert!(seen.lock().unwrap().is_empty(), "nothing to dispatch");
    assert_eq!(
        texts(&items).last().map(String::as_str),
        Some(r#"Answer { text: "no calls here", stop: ToolUse }"#),
        "the reported stop is what the event carries"
    );
}

#[test]
fn a_second_prompt_sends_the_transcript_the_first_turn_left() {
    // R18 + R17: the whole conversation, and nothing standing in front of it.
    let (provider, probe) = Scripted::new(vec![
        vec![
            text_delta("first"),
            completed(assistant(vec![text("first")], Some(StopReason::EndTurn))),
        ],
        vec![
            text_delta("second"),
            completed(assistant(vec![text("second")], Some(StopReason::EndTurn))),
        ],
    ]);
    let handle = agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    drain(handle.prompt("s", "turn one"));
    drain(handle.prompt("s", "turn two"));
    let requests = probe.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].messages,
        vec![user("turn one")],
        "R17: no synthesised instruction before the prompt"
    );
    assert_eq!(
        requests[1].messages,
        vec![
            user("turn one"),
            assistant(vec![text("first")], Some(StopReason::EndTurn)),
            user("turn two"),
        ]
    );
}

#[test]
fn every_request_carries_every_registered_tool_in_registration_order() {
    // R6, R13.
    let (provider, probe) = Scripted::new(vec![
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "b".into(),
                args: json!({}),
            })),
            completed(assistant(
                vec![call("c1", "b", json!({}))],
                Some(StopReason::ToolUse),
            )),
        ],
        vec![
            text_delta("done"),
            completed(assistant(vec![text("done")], Some(StopReason::EndTurn))),
        ],
    ]);
    let (z, _) = Recorder::new("z");
    let (a, _) = Recorder::new("a");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![z, a],
    );
    drain(handle.prompt("s", "list your tools"));
    let requests = probe.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(
            request
                .tools
                .iter()
                .map(|spec| spec.name.as_str())
                .collect::<Vec<_>>(),
            vec!["z", "a"]
        );
    }

    let (provider, probe) = Scripted::answering("none");
    let handle = agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    drain(handle.prompt("s", "no tools here"));
    assert!(probe.requests()[0].tools.is_empty(), "R13");
}

#[test]
fn one_registered_tool_named_twice_in_a_round_is_entered_twice_with_its_own_args() {
    // R26: one registration, two calls, each entry getting its own `args`, two results in call order.
    let (provider, _probe) = Scripted::new(vec![
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "sched".into(),
                args: json!({"n": 1}),
            })),
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c2".into(),
                name: "sched".into(),
                args: json!({"k": 2}),
            })),
            completed(assistant(
                vec![
                    call("c1", "sched", json!({"n": 1})),
                    call("c2", "sched", json!({"k": 2})),
                ],
                Some(StopReason::ToolUse),
            )),
        ],
        vec![
            text_delta("done"),
            completed(assistant(vec![text("done")], Some(StopReason::EndTurn))),
        ],
    ]);
    let (scheduled, seen) = Recorder::new("sched");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![scheduled],
    );
    let items = drain(handle.prompt("s", "twice the same tool"));
    let entered = seen.lock().unwrap().clone();
    assert_eq!(
        entered,
        vec![json!({"n": 1}), json!({"k": 2})],
        "one entry per call, each with its own arguments"
    );
    assert_eq!(
        texts(&items),
        vec![
            r#"ToolCall(ToolCall { id: "c1", name: "sched", args: Object {"n": Number(1)} })"#,
            r#"ToolCall(ToolCall { id: "c2", name: "sched", args: Object {"k": Number(2)} })"#,
            r#"ToolResult { id: "c1", content: "ok({\"n\":1})" }"#,
            r#"ToolResult { id: "c2", content: "ok({\"k\":2})" }"#,
            r#"Text("done")"#,
            r#"Answer { text: "done", stop: EndTurn }"#,
        ],
        "both announced before either result, results in call order"
    );
}

#[test]
fn two_calls_of_one_round_run_together_and_are_recorded_in_call_order() {
    // R3's two claims in one fixture. Concurrency: both entries are in the log before either ends.
    // Ordering: the *second* call is scheduled to finish first, so a dispatcher that appended results
    // as calls completed would store them second-then-first, and the transcript says otherwise.
    let log = Arc::new(Mutex::new(Vec::new()));
    let first = Scheduled::new("w-first", log.clone());
    let second = Scheduled::new("w-second", log.clone());
    let (provider, _probe) = Scripted::new(vec![
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "w-first".into(),
                args: json!({"parks": 3}),
            })),
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c2".into(),
                name: "w-second".into(),
                args: json!({"parks": 1}),
            })),
            completed(assistant(
                vec![
                    call("c1", "w-first", json!({"parks": 3})),
                    call("c2", "w-second", json!({"parks": 1})),
                ],
                Some(StopReason::ToolUse),
            )),
        ],
        vec![
            text_delta("done"),
            completed(assistant(vec![text("done")], Some(StopReason::EndTurn))),
        ],
    ]);
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![first, second],
    );
    drain(handle.prompt("s", "out of order"));
    let entries = log.lock().unwrap().clone();
    let first_end = entries
        .iter()
        .position(|entry| entry.ends_with("end"))
        .expect("a call finished");
    assert_eq!(
        entries[..first_end]
            .iter()
            .filter(|entry| entry.ends_with("start"))
            .count(),
        2,
        "both calls must be entered before either finishes: {entries:?}"
    );
    assert!(
        entries.iter().position(|e| e == "w-second: end").unwrap()
            < entries.iter().position(|e| e == "w-first: end").unwrap(),
        "the fixture has to finish the second call first: {entries:?}"
    );
    assert_eq!(
        transcript(&handle, "s")
            .iter()
            .filter(|message| message.role == Role::Tool)
            .cloned()
            .collect::<Vec<_>>(),
        vec![
            tool_result("c1", "w-first: done"),
            tool_result("c2", "w-second: done"),
        ],
        "the results answer the calls in the order the model made them"
    );
}

#[test]
fn one_registration_parked_differently_still_announces_both_calls_before_any_result() {
    // R26 + R19 on a single registration: the round cannot show a result for a call it has not
    // shown, and both entries carry their own arguments.
    let log = Arc::new(Mutex::new(Vec::new()));
    let scheduled = Scheduled::new("sched", log.clone());
    let (provider, _probe) = Scripted::new(vec![
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "sched".into(),
                args: json!({"parks": 2, "n": 1}),
            })),
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c2".into(),
                name: "sched".into(),
                args: json!({"parks": 0, "k": 2}),
            })),
            completed(assistant(
                vec![
                    call("c1", "sched", json!({"parks": 2, "n": 1})),
                    call("c2", "sched", json!({"parks": 0, "k": 2})),
                ],
                Some(StopReason::ToolUse),
            )),
        ],
        vec![
            text_delta("done"),
            completed(assistant(vec![text("done")], Some(StopReason::EndTurn))),
        ],
    ]);
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![scheduled],
    );
    let items = drain(handle.prompt("s", "same tool twice, unevenly"));
    let events: Vec<&Event> = items
        .iter()
        .map(|item| item.as_ref().expect("no error in this turn"))
        .collect();
    let announced: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| matches!(event, Event::ToolCall(_)))
        .map(|(index, _)| index)
        .collect();
    let first_result = events
        .iter()
        .position(|event| matches!(event, Event::ToolResult { .. }))
        .expect("a result follows the announcements");
    assert!(
        announced.iter().all(|index| *index < first_result),
        "a result appeared before every call was announced: {events:?}"
    );
    assert_eq!(
        log.lock().unwrap().clone(),
        vec!["sched: start", "sched: start", "sched: end", "sched: end"]
    );
}

#[test]
fn an_unknown_name_is_answered_with_its_text_and_a_failing_tool_with_its_error() {
    // R7, R8, R14: neither ends the turn, and each call is answered exactly once.
    struct Boom;
    #[crate::async_trait]
    impl Tool for Boom {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "boom".into(),
                description: String::new(),
                parameters: json!({}),
            }
        }
        async fn call(&self, _args: &Value) -> Result<String, BoxError> {
            Err("disk on fire".into())
        }
    }
    let (provider, probe) = Scripted::new(vec![
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "ghost".into(),
                args: json!({}),
            })),
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c2".into(),
                name: "boom".into(),
                args: json!({}),
            })),
            completed(assistant(
                vec![
                    call("c1", "ghost", json!({})),
                    call("c2", "boom", json!({})),
                ],
                Some(StopReason::ToolUse),
            )),
        ],
        vec![
            text_delta("survived"),
            completed(assistant(vec![text("survived")], Some(StopReason::EndTurn))),
        ],
    ]);
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![Arc::new(Boom)],
    );
    let items = drain(handle.prompt("s", "both ways to fail a call"));
    assert_eq!(probe.started(), 2, "the turn continued past both failures");
    assert_eq!(
        transcript(&handle, "s"),
        vec![
            user("both ways to fail a call"),
            assistant(
                vec![
                    call("c1", "ghost", json!({})),
                    call("c2", "boom", json!({})),
                ],
                Some(StopReason::ToolUse)
            ),
            tool_result("c1", "no such tool: ghost"),
            tool_result("c2", "disk on fire"),
            assistant(vec![text("survived")], Some(StopReason::EndTurn)),
        ]
    );
    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "{items:?}"
    );
}

#[test]
fn a_length_round_answers_every_call_without_running_any_of_them() {
    // R3 + R7: truncation's text wins, the registered tool is not entered, and the loop re-asks
    // because the round still called for tools.
    let (provider, probe) = Scripted::new(vec![
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "echo".into(),
                args: json!({}),
            })),
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c2".into(),
                name: "ghost".into(),
                args: json!({}),
            })),
            completed(assistant(
                vec![
                    call("c1", "echo", json!({})),
                    call("c2", "ghost", json!({})),
                ],
                Some(StopReason::Length),
            )),
        ],
        vec![
            text_delta("recovered"),
            completed(assistant(
                vec![text("recovered")],
                Some(StopReason::EndTurn),
            )),
        ],
    ]);
    let (echo, seen) = Recorder::new("echo");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let items = drain(handle.prompt("s", "cut off"));
    assert!(
        seen.lock().unwrap().is_empty(),
        "a truncated round must not execute its calls"
    );
    assert_eq!(probe.started(), 2);
    assert_eq!(
        texts(&items),
        vec![
            r#"ToolCall(ToolCall { id: "c1", name: "echo", args: Object {} })"#,
            r#"ToolCall(ToolCall { id: "c2", name: "ghost", args: Object {} })"#,
            r#"ToolResult { id: "c1", content: "truncated answer: tool call not executed" }"#,
            r#"ToolResult { id: "c2", content: "truncated answer: tool call not executed" }"#,
            r#"Text("recovered")"#,
            r#"Answer { text: "recovered", stop: EndTurn }"#,
        ]
    );
}

#[test]
fn the_budget_reports_its_snapshot_after_that_many_requests_and_runs_the_last_round() {
    // R9: checked before `complete`, so the round that exhausts the budget still dispatches; the
    // prompt is recorded before the first check.
    let round = || {
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "echo".into(),
                args: json!({}),
            })),
            completed(assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse),
            )),
        ]
    };
    let (provider, probe) = Scripted::new(vec![round(), round()]);
    let (echo, seen) = Recorder::new("echo");
    let handle = agent(provider, MemoryStore::default(), 2, vec![echo]);
    let items = drain(handle.prompt("s", "never stops on its own"));
    assert!(
        matches!(
            items.last(),
            Some(Err(CoreError::LimitReached { calls: 2 }))
        ),
        "{items:?}"
    );
    assert_eq!(probe.started(), 2, "the third request is never attempted");
    assert_eq!(
        seen.lock().unwrap().len(),
        2,
        "the exhausting round dispatched"
    );
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::Answer { .. })))
    );
    let stored = transcript(&handle, "s");
    assert_eq!(stored[0], user("never stops on its own"));
    assert_eq!(
        stored.len(),
        1 + 2 * 2,
        "prompt, then message + result per round"
    );

    // Zero budget: no request at all, and the prompt still recorded.
    let (provider, probe) = Scripted::answering("must not be asked");
    let handle = agent(provider, MemoryStore::default(), 0, vec![]);
    let items = drain(handle.prompt("s", "budget of none"));
    assert!(matches!(
        items.last(),
        Some(Err(CoreError::LimitReached { calls: 0 }))
    ));
    assert_eq!(probe.started(), 0);
    assert_eq!(transcript(&handle, "s"), vec![user("budget of none")]);
}

#[test]
fn the_budget_snapshot_is_taken_on_the_first_poll_not_inside_prompt() {
    // R24's rule, at the level a unit test can reach: a reload between `prompt` and the first poll
    // is seen by that turn.
    let round = || {
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "echo".into(),
                args: json!({}),
            })),
            completed(assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse),
            )),
        ]
    };
    let (provider, probe) = Scripted::new(vec![round(), round(), round()]);
    let (echo, _) = Recorder::new("echo");
    let handle = agent(provider, MemoryStore::default(), 3, vec![echo]);
    let stream = handle.prompt("s", "reload me before polling");
    handle.set_config(Config::new(1));
    let items = drain(stream);
    assert!(
        matches!(
            items.last(),
            Some(Err(CoreError::LimitReached { calls: 1 }))
        ),
        "the snapshot is the one the first poll saw, got {items:?}"
    );
    assert_eq!(probe.started(), 1);
}

#[test]
fn a_provider_that_cannot_start_a_round_records_no_assistant_message() {
    // R10.
    struct Refusing;
    #[crate::async_trait]
    impl Provider for Refusing {
        async fn complete(
            &self,
            _req: &CompletionRequest,
        ) -> Result<crate::BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError> {
            Err("provider offline".into())
        }
    }
    let handle = agent(Refusing, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(handle.prompt("s", "hello?"));
    assert_eq!(items.len(), 1, "the turn ends at its one error");
    let error = items[0].as_ref().expect_err("the turn ended in one error");
    assert!(matches!(error, CoreError::Provider(_)));
    assert_eq!(
        std::error::Error::source(error).map(ToString::to_string),
        Some("provider offline".into())
    );
    assert_eq!(transcript(&handle, "s"), vec![user("hello?")]);
}

#[test]
fn a_mid_round_provider_failure_keeps_its_partial_and_dispatches_nothing() {
    // R20: one assistant message with `stop == Error`, no tool call event, one error, one request.
    let (provider, probe) = Scripted::new(vec![vec![
        Step::Event(ProviderEvent::Thinking("half a thought".into())),
        text_delta("some "),
        text_delta("arrived"),
        Step::Event(ProviderEvent::ToolCall(ToolCall {
            id: "c1".into(),
            name: "echo".into(),
            args: json!({}),
        })),
        Step::Fail("stream exploded"),
    ]]);
    let (echo, seen) = Recorder::new("echo");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let items = drain(handle.prompt("s", "half an answer"));
    assert_eq!(
        probe.started(),
        1,
        "no further provider call after a failed stream"
    );
    assert_eq!(
        probe.polled(),
        5,
        "the deltas, the call and the failure, and nothing past the stream's end"
    );
    assert!(seen.lock().unwrap().is_empty(), "nothing is dispatched");
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::ToolCall { .. }))),
        "a call from a failed round must not be announced: {items:?}"
    );
    assert_eq!(
        texts(&items),
        vec![
            r#"Thinking("half a thought")"#,
            r#"Text("some ")"#,
            r#"Text("arrived")"#,
            "Err(provider: stream exploded)",
        ]
    );
    assert_eq!(
        transcript(&handle, "s"),
        vec![
            user("half an answer"),
            assistant(vec![text("some arrived")], Some(StopReason::Error)),
        ]
    );
}

#[test]
fn a_stream_that_never_reports_completed_is_a_failed_round_with_cores_own_text() {
    // R20's second half, and R19's "Ok(None) is never a way to end a round".
    let (provider, probe) = Scripted::new(vec![vec![text_delta("trailing off"), Step::End]]);
    let handle = agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(handle.prompt("s", "fade out"));
    assert_eq!(probe.started(), 1);
    let error = items
        .last()
        .unwrap()
        .as_ref()
        .expect_err("the turn ended in one error");
    assert_eq!(
        std::error::Error::source(error).map(ToString::to_string),
        Some(crate::NO_COMPLETED.into())
    );
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::Answer { .. }))),
        "a stream that ended without a report cannot answer: {items:?}"
    );
    assert_eq!(
        transcript(&handle, "s"),
        vec![
            user("fade out"),
            assistant(vec![text("trailing off")], Some(StopReason::Error)),
        ]
    );
}

#[test]
fn a_store_that_refuses_ends_the_turn_and_keeps_what_was_written() {
    // R15, three moments in a turn: the start-of-turn read, the prompt append, and a result's
    // append. Only the last has anything earlier to keep.
    let store = Failing {
        fail_messages_at: vec![0],
        ..Failing::new()
    };
    let (provider, probe) = Scripted::answering("never asked");
    let handle = agent(provider, store, DEFAULT_MAX_CALLS, vec![]);
    let items = drain(handle.prompt("s", "read me first"));
    assert_eq!(probe.started(), 0, "the transcript could not be read");
    let error = items
        .last()
        .unwrap()
        .as_ref()
        .expect_err("the turn ended in one error");
    assert!(matches!(error, CoreError::Storage(_)), "{error:?}");
    assert_eq!(
        std::error::Error::source(error).map(ToString::to_string),
        Some("read 0 refused".into())
    );

    let store = Failing {
        fail_append_at: vec![0],
        ..Failing::new()
    };
    let (provider, probe) = Scripted::answering("never asked");
    let handle = agent(provider, store, DEFAULT_MAX_CALLS, vec![]);
    let items = drain(handle.prompt("s", "write me first"));
    assert_eq!(
        probe.started(),
        0,
        "no provider call follows a failed prompt append"
    );
    assert!(matches!(
        items.last().unwrap().as_ref().err(),
        Some(CoreError::Storage(_))
    ));

    // Appends: 0 prompt, 1 round assistant, 2 first result, 3 second result.
    let store = Failing {
        fail_append_at: vec![3],
        ..Failing::new()
    };
    let (provider, probe) = Scripted::new(vec![vec![
        Step::Event(ProviderEvent::ToolCall(ToolCall {
            id: "c1".into(),
            name: "echo".into(),
            args: json!({"n": 1}),
        })),
        Step::Event(ProviderEvent::ToolCall(ToolCall {
            id: "c2".into(),
            name: "echo".into(),
            args: json!({"n": 2}),
        })),
        completed(assistant(
            vec![
                call("c1", "echo", json!({"n": 1})),
                call("c2", "echo", json!({"n": 2})),
            ],
            Some(StopReason::ToolUse),
        )),
    ]]);
    let (echo, _) = Recorder::new("echo");
    let handle = agent(provider, store, DEFAULT_MAX_CALLS, vec![echo]);
    let items = drain(handle.prompt("s", "two results, one unwritable"));
    assert_eq!(probe.started(), 1, "the turn ended at the failed write");
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::Answer { .. }))),
        "no Answer past a storage error"
    );
    assert_eq!(
        transcript(&handle, "s"),
        vec![
            user("two results, one unwritable"),
            assistant(
                vec![
                    call("c1", "echo", json!({"n": 1})),
                    call("c2", "echo", json!({"n": 2})),
                ],
                Some(StopReason::ToolUse)
            ),
            tool_result("c1", "ok({\"n\":1})"),
        ],
        "the round's message and the writable result stay; the refused one is absent"
    );
    let emitted: Vec<String> = items
        .iter()
        .filter_map(|item| match item {
            Ok(Event::ToolResult { id, .. }) => Some(id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        emitted,
        vec!["c1".to_string()],
        "stream and store agree (R19)"
    );
}

#[test]
fn a_turn_makes_no_provider_call_and_records_nothing_until_polled() {
    // R21 end to end: `prompt` alone is inert.
    let (provider, probe) = Scripted::answering("should never run");
    let handle = agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let stream = handle.prompt("s", "I will not be read");
    drop(stream);
    assert_eq!(probe.started(), 0);
    assert_eq!(transcript(&handle, "s"), Vec::<Message>::new());
}

#[test]
fn dropping_a_turn_mid_round_drops_the_provider_stream_it_held() {
    // R21's witness, in-process: the provider stream standing in for an open connection is dropped
    // with the turn, so nothing streams on after the consumer left.
    let dropped = Arc::new(AtomicUsize::new(0));
    struct Guard(Arc<AtomicUsize>);
    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let counted = dropped.clone();
    struct Gated {
        guard: Guard,
    }
    #[crate::async_trait]
    impl Provider for Gated {
        async fn complete(
            &self,
            _req: &CompletionRequest,
        ) -> Result<crate::BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError> {
            /// Streams nothing and parks on its first poll, holding the drop witness: a provider
            /// with an open connection whose consumer stopped reading.
            struct Parked {
                _guard: Guard,
                parked: bool,
            }
            impl Stream for Parked {
                type Item = Result<ProviderEvent, BoxError>;
                fn poll_next(
                    self: Pin<&mut Self>,
                    _cx: &mut Context<'_>,
                ) -> Poll<Option<Self::Item>> {
                    let me = self.get_mut();
                    if me.parked {
                        return Poll::Ready(None);
                    }
                    me.parked = true;
                    Poll::Pending
                }
            }
            Ok(Box::pin(Parked {
                _guard: Guard(self.guard.0.clone()),
                parked: false,
            }))
        }
    }
    let handle = agent(
        Gated {
            guard: Guard(counted.clone()),
        },
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![],
    );
    let mut stream = handle.prompt("s", "abandoned");
    assert!(poll_stream(&mut stream).is_pending());
    assert_eq!(dropped.load(Ordering::SeqCst), 0);
    drop(stream);
    assert_eq!(
        dropped.load(Ordering::SeqCst),
        1,
        "the provider stream must go when the turn is dropped"
    );
    assert_eq!(
        transcript(&handle, "s"),
        vec![user("abandoned")],
        "the prompt stays; the unfinished round records nothing"
    );
    let _ = Parking;
}

#[test]
fn the_store_is_never_held_across_a_provider_call() {
    // R22's `Send` claim, and the deadlock a guard held across `complete` would cause: this provider
    // reads the agent's own store from inside `complete`, through a handle the test kept. If the loop
    // held the `MutexGuard` across the call, the read would block forever on this same thread.
    //
    // The log pins where the reads fall. A request carries `store.messages(session)` read at the
    // moment of the call (R5), so every round reads once more after the start-of-turn read, and both
    // land outside `complete` — which is what lets the provider read the same store itself.
    #[derive(Clone, Default)]
    struct Shared {
        log: Arc<Mutex<Vec<String>>>,
    }
    #[derive(Default)]
    struct Watching {
        shared: Shared,
        inner: MemoryStore,
    }
    impl SessionStore for Watching {
        fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError> {
            self.shared
                .log
                .lock()
                .map_err(|poison| format!("Watching log lock poisoned: {poison:?}"))?
                .push(format!("append {session}: {}", message.role == Role::User));
            self.inner.append(session, message)
        }
        fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError> {
            self.shared
                .log
                .lock()
                .map_err(|poison| format!("Watching log lock poisoned: {poison:?}"))?
                .push(format!("read {session}"));
            // Not a fixed `Vec::new()`: R5's claim is that a request carries what the *store* holds,
            // so a request assembled before the prompt was appended and one assembled from a
            // transcript the loop dropped on the floor both have to read differently here.
            self.inner.messages(session)
        }
    }
    struct Reader {
        shared: Shared,
        calls: Arc<AtomicUsize>,
    }
    #[crate::async_trait]
    impl Provider for Reader {
        async fn complete(
            &self,
            req: &CompletionRequest,
        ) -> Result<crate::BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError> {
            let index = self.calls.fetch_add(1, Ordering::SeqCst);
            // The load-bearing line: a second observation of the transcript, from inside the round.
            let inside = req.messages.len();
            self.shared
                .log
                .lock()
                .unwrap()
                .push(format!("request {index} saw {inside} messages"));
            Ok(Box::pin(futures_iter(vec![Ok(ProviderEvent::Completed {
                message: assistant(vec![text("ok")], Some(StopReason::EndTurn)),
            })])))
        }
    }
    let watching_shared = Shared::default();
    let watching = Watching {
        shared: watching_shared.clone(),
        inner: MemoryStore::default(),
    };
    let shared = watching_shared.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let handle = agent(
        Reader {
            shared: shared.clone(),
            calls: calls.clone(),
        },
        watching,
        DEFAULT_MAX_CALLS,
        vec![],
    );
    let items = drain(handle.prompt("s", "watch the lock"));
    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "{items:?}"
    );
    let entries = shared.log.lock().unwrap().clone();
    assert_eq!(
        entries,
        vec![
            "read s",
            "append s: true",
            "read s",
            "request 0 saw 1 messages",
            "append s: false",
        ],
        "every read and append happens outside the provider call, and the request carried the prompt"
    );
}

#[test]
fn a_turn_runs_its_provider_and_its_tools_on_the_driving_thread() {
    // R22: no spawn anywhere in the loop. Asserted on both halves of a round, including the tool,
    // which is where a worker-thread dispatcher would show up.
    let (provider, probe) = Scripted::new(vec![
        vec![
            Step::Event(ProviderEvent::ToolCall(ToolCall {
                id: "c1".into(),
                name: "echo".into(),
                args: json!({}),
            })),
            completed(assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse),
            )),
        ],
        vec![
            text_delta("done"),
            completed(assistant(vec![text("done")], Some(StopReason::EndTurn))),
        ],
    ]);
    let (echo, _seen) = Recorder::new("echo");
    let handle = agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let driver = std::thread::current().id();
    drain(handle.prompt("s", "same thread"));
    let provider_threads = probe.threads();
    assert!(!provider_threads.is_empty());
    assert!(
        provider_threads.iter().all(|id| *id == driver),
        "provider polled on {provider_threads:?}, expected {driver:?}"
    );
}

#[test]
fn an_answer_is_emitted_only_after_its_message_is_in_the_store() {
    // R1: a consumer that reads the store on seeing `Answer` must never race the loop.
    //
    // Two halves, and only the second can see the ordering. The answering emission is the terminal
    // item, and `Tx::finish` does not park (see `crate::stream`), so the poll that hands `Answer`
    // over also runs whatever the loop does next: a loop that emitted first and appended after had
    // finished appending before the consumer was given the item. The read below is therefore the
    // consumer's view — the message is there, and it goes red if the append is skipped, moved past
    // the end of the turn, or handed over through a parking emit (which is what lets a consumer
    // read between the item and the write) — while the refused append is what the order itself
    // shows up in.
    let (provider, _probe) = Scripted::answering("recorded");
    let handle = agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let mut stream = handle.prompt("s", "store first");
    let mut seen_answer_with = None;
    loop {
        match poll_stream(&mut stream) {
            Poll::Ready(Some(Ok(Event::Answer { .. }))) => {
                // The witness: the store read happens with the item in hand, not after the drain.
                seen_answer_with = Some(transcript(&handle, "s"));
            }
            Poll::Ready(Some(_)) => {}
            Poll::Ready(None) => break,
            Poll::Pending => continue,
        }
    }
    assert_eq!(
        seen_answer_with,
        Some(vec![
            user("store first"),
            assistant(vec![text("recorded")], Some(StopReason::EndTurn)),
        ]),
        "the answer's own message is already stored when the event is handed over"
    );

    // The half that cannot be satisfied by an emitting-first loop: the answering append is refused,
    // so the answer exists only as an event, and R1's order says the consumer never sees it. Appends
    // in order: 0 the prompt, 1 the answering assistant message.
    let store = Failing {
        fail_append_at: vec![1],
        ..Failing::new()
    };
    let (provider, probe) = Scripted::answering("nowhere to go");
    let handle = agent(provider, store, DEFAULT_MAX_CALLS, vec![]);
    let items = drain(handle.prompt("s", "an answer with nowhere to go"));
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::Answer { .. }))),
        "an answer that was never appended must not be handed over: {items:?}"
    );
    assert!(
        matches!(
            items.last().unwrap().as_ref().err(),
            Some(CoreError::Storage(_))
        ),
        "the refused append is the turn's one error"
    );
    assert_eq!(probe.started(), 1, "the turn ended at the failed write");
    assert_eq!(
        transcript(&handle, "s"),
        vec![user("an answer with nowhere to go")],
        "the prompt stays and the unwritable answer is absent"
    );
}
