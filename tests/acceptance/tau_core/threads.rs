//! R22: a turn runs on whichever thread drives it. Two observables under one heading — thread
//! identity across a whole turn, and the `Send + 'static` bound on the returned stream — so several
//! tests, per the waiver named under the spec's Public surface.
use super::util::*;

/// R22: driving a turn with `futures::executor::block_on` runs the provider's `complete`, every poll
/// of the stream it returned, and every poll of every `Tool::call` on the calling thread.
///
/// The tool side is what makes this a witness rather than a formality: an implementation that
/// dispatches tools on a worker thread still shows the right thread inside the provider, so the tool
/// records its `ThreadId` on *every* poll, including the polls that return `Pending`.
#[test]
fn a_turn_runs_on_whichever_thread_drives_it_R22() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
                ev(ProviderEvent::Thinking("hm".into())),
                ev(ProviderEvent::ToolCall(raw_call(
                    "c1",
                    "witness",
                    json!({"n": 1}),
                ))),
                ev(ProviderEvent::ToolCall(raw_call(
                    "c2",
                    "witness",
                    json!({"n": 2}),
                ))),
            ],
            assistant(
                vec![
                    call("c1", "witness", json!({"n": 1})),
                    call("c2", "witness", json!({"n": 2})),
                ],
                Some(StopReason::ToolUse),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("done".into()))],
            assistant(vec![text("done")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let log = Log::new();
    let [first, second] = OverlapTool::pair("witness", &log, 2);
    let tool_threads = first.threads.clone();
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![first, second],
    );
    let driver = std::thread::current().id();

    let items = drain(agent.prompt(SESSION, "same thread throughout"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R22: turn did not answer: {items:?}"
    );
    // The witness really did overlap, so the two calls' polls interleave instead of running in a row.
    assert_eq!(
        log.entries(),
        vec!["start", "start", "end", "end"],
        "R22: the tool's Pending path must be exercised, or its thread record proves nothing"
    );
    let provider_threads = probe.threads();
    assert!(
        !provider_threads.is_empty(),
        "R22: the provider recorded no polls"
    );
    assert!(
        provider_threads.iter().all(|id| *id == driver),
        "R22: provider complete + stream polls ran on {provider_threads:?}, expected all {driver:?}"
    );
    let tools = tool_threads.lock().expect("tool threads").clone();
    assert!(
        tools.len() >= 4,
        "R22: two calls, each parking once and completing once, is at least four tool polls, got {tools:?}",
    );
    assert!(
        tools.iter().all(|id| *id == driver),
        "R22: a tool was polled off the driving thread: {tools:?} (expected all {driver:?})"
    );
}

/// R22: the stream `prompt` returns is `Send + 'static`, checked at compile time. A consumer can move
/// it to another thread or hand it to a runtime core has never heard of. Nothing here reaches for
/// `select_all`: merging several turns is not a requirement of this issue.
#[test]
fn the_turns_stream_is_send_and_static_R22() {
    /// The bound, spelled as a generic so it fails at compile time rather than at runtime.
    fn assert_send_static<S: futures::Stream + Send + 'static>(_: &S) {}

    let provider = ScriptedProvider::answers("portable");
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let stream = agent.prompt(SESSION, "move me");
    assert_send_static(&stream);

    // And the compile-time claim, executed: hand the same stream to another thread and finish it.
    let handle = std::thread::spawn(move || drain(stream));
    let items = handle
        .join()
        .expect("R22: driving the turn from another thread");

    assert_stream(
        "R22",
        &items,
        &[
            Event::Text("portable".into()),
            Event::Answer {
                text: "portable".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
}

/// R22, the other direction from the test above: a turn driven from a worker thread records *that*
/// thread. A turn that pinned itself to the thread that called `prompt` shows up here as a thread
/// that is not the one recorded.
#[test]
fn a_turn_driven_from_a_worker_thread_runs_there_R22() {
    let provider = ScriptedProvider::answers("on the worker");
    let probe = provider.probe();
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let main = std::thread::current().id();

    let (items, driver, provider_threads) = std::thread::spawn(move || {
        let driver = std::thread::current().id();
        let items = drain(agent.prompt(SESSION, "worker thread turn"));
        (items, driver, probe.threads())
    })
    .join()
    .expect("R22: worker thread panicked");

    assert_ne!(
        driver, main,
        "R22: fixture wiring — the turn was not driven from a spawned thread"
    );
    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R22: turn did not answer: {items:?}"
    );
    assert!(
        !provider_threads.is_empty(),
        "R22: the provider recorded no polls"
    );
    assert!(
        provider_threads.iter().all(|id| *id == driver),
        "R22: a turn driven from {driver:?} polled the provider on {provider_threads:?}"
    );
}
