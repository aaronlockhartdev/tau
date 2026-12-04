//! Failure paths: a provider that cannot start, a provider that fails mid-round, and a store that
//! refuses (R10, R15, R20).
use crate::util::*;

/// R10: `Provider::complete` itself returning `Err` ends the turn with one
/// `Err(CoreError::Provider)` carrying that error, makes no further provider call, and appends no
/// assistant message — the round never began, so there is nothing to record.
#[test]
fn provider_that_cannot_start_a_round_ends_the_turn_R10() {
    // The provider refuses before handing over a stream: a scripted stream cannot express that, so
    // this is the one fixture that stands alone.
    struct Refusing {
        started: Arc<std::sync::Mutex<usize>>,
    }

    #[async_trait]
    impl Provider for Refusing {
        async fn complete(
            &self,
            _req: &CompletionRequest,
        ) -> Result<BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError> {
            *self.started.lock().expect("started") += 1;
            Err("provider offline".into())
        }
    }

    let started = Arc::new(std::sync::Mutex::new(0usize));
    let provider = Refusing {
        started: started.clone(),
    };
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "hello?"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Provider(_)),
        "R10: expected CoreError::Provider, got {error:?}"
    );
    assert_eq!(
        source_text(&error).as_deref(),
        Some("provider offline"),
        "R10: source() carries the provider's own error text"
    );
    assert_eq!(
        *started.lock().expect("started"),
        1,
        "R10: no further provider call after a round could not start"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![user("hello?")],
        "R10: the prompt stays, and no assistant message is appended"
    );
    assert_ends_after_terminal("R10", &items);
}

/// R15: a start-of-turn `messages` read that fails surfaces as `Err(CoreError::Storage)`, and the
/// provider is never asked — so the transcript stays at its pre-turn contents.
#[test]
fn failed_start_of_turn_read_surfaces_as_storage_error_R15() {
    let store = FailingStore::new().fail_messages([0]);
    let provider = ScriptedProvider::answers("never asked");
    let probe = provider.probe();
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "read me first"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Storage(_)),
        "R15: expected CoreError::Storage, got {error:?}"
    );
    assert_eq!(
        source_text(&error).as_deref(),
        Some("read 0 refused by test"),
        "R15: source() carries the store's own error text"
    );
    assert_eq!(
        probe.started(),
        0,
        "R15: the transcript could not be read, so the provider is not asked"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        Vec::<Message>::new(),
        "R15: a turn that could not begin records nothing"
    );
}

/// R15: a user-prompt append that fails surfaces as `Storage`, and no provider call follows it.
#[test]
fn failed_user_prompt_append_surfaces_as_storage_error_and_stops_the_turn_R15() {
    let store = FailingStore::new().fail_append([0]);
    let provider = ScriptedProvider::answers("never asked");
    let probe = provider.probe();
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "write me first"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Storage(_)),
        "R15: expected CoreError::Storage, got {error:?}"
    );
    assert_eq!(
        source_text(&error).as_deref(),
        Some("append 0 refused by test"),
        "R15: source() carries the store's own error text"
    );
    assert_eq!(
        probe.started(),
        0,
        "R15: no provider call follows a failed user-prompt append"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        Vec::<Message>::new(),
        "R15: the failed append left the pre-turn transcript unchanged — append promises that on Err"
    );
}

/// R15: a failure on a round assistant's append keeps the prompt, and the answering round's append
/// keeps everything before it while emitting no `Event::Answer`.
#[test]
fn failed_assistant_appends_keep_what_was_recorded_R15() {
    // Round assistant append fails: the turn stops there, prompt only.
    let store = FailingStore::new().fail_append([1]);
    let provider = ScriptedProvider::answers("cannot be stored");
    let probe = provider.probe();
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "first turn"));

    assert!(
        matches!(terminal_error(&items), CoreError::Storage(_)),
        "R15: expected CoreError::Storage, got {items:?}"
    );
    assert_eq!(
        probe.started(),
        1,
        "R15: no provider call follows the failed assistant append"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![user("first turn")],
        "R15: the prompt stays; the message that could not be written is absent"
    );

    // Answering-round append fails: earlier rounds stay, and no Answer is emitted (R1).
    // Appends in order: 0 prompt, 1 round assistant, 2 result, 3 answering assistant.
    let store = FailingStore::new().fail_append([3]);
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "c1",
                "echo",
                json!({}),
            )))],
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("doomed".into()))],
            assistant(vec![text("doomed")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let (echo, _) = EchoTool::new("echo");
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![echo]);
    let items = drain(agent.prompt(SESSION, "second turn"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Storage(_)),
        "R15: expected CoreError::Storage, got {error:?}"
    );
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::Answer { .. }))),
        "R15: an answer that could not be stored emits no Event::Answer"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("second turn"),
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse)
            ),
            tool_result("c1", "ok({})"),
        ],
        "R15: nothing already recorded is removed"
    );
    assert_eq!(
        probe.started(),
        2,
        "R15: the turn ended at the failed write"
    );
}

/// R15: a tool-result append that fails leaves that round's assistant message in place, stores only
/// the results whose appends succeeded, and ends the turn there.
#[test]
fn failed_tool_result_append_keeps_the_rounds_assistant_message_R15() {
    let store = FailingStore::new().fail_append([3]);
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
                ev(ProviderEvent::ToolCall(raw_call(
                    "c1",
                    "echo",
                    json!({"n": 1}),
                ))),
                ev(ProviderEvent::ToolCall(raw_call(
                    "c2",
                    "echo",
                    json!({"n": 2}),
                ))),
            ],
            assistant(
                vec![
                    call("c1", "echo", json!({"n": 1})),
                    call("c2", "echo", json!({"n": 2})),
                ],
                Some(StopReason::ToolUse),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("never reached".into()))],
            assistant(vec![text("never reached")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let (echo, _) = EchoTool::new("echo");
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![echo]);
    let items = drain(agent.prompt(SESSION, "two results, one unwritable"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Storage(_)),
        "R15: expected CoreError::Storage, got {error:?}"
    );
    assert_eq!(
        transcript(&agent, SESSION),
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
        "R15: the round's assistant message and the writable result stay; the refused one is absent"
    );
    assert_eq!(
        probe.started(),
        1,
        "R15: the turn ended at the failed write"
    );
    // R19's agreement between transcript and stream: the refused result is absent from both.
    let emitted: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            Ok(Event::ToolResult { id, .. }) => Some(id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        emitted,
        vec!["c1"],
        "R19: only results whose appends succeeded are emitted"
    );
}

/// R20: a provider stream that yields `Err` after some deltas ends the turn with one
/// `Err(CoreError::Provider)` carrying that text, records exactly one partial assistant message with
/// `stop == Error`, dispatches nothing, and makes no further provider call.
#[test]
fn provider_stream_failing_mid_round_keeps_the_partial_R20() {
    let provider = ScriptedProvider::new(vec![Round::failing(vec![
        ev(ProviderEvent::Thinking("half a thought".into())),
        ev(ProviderEvent::Text("some ".into())),
        ev(ProviderEvent::Text("arrived".into())),
        fail("stream exploded"),
    ])]);
    let probe = provider.probe();
    let (echo, seen) = EchoTool::new("echo");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let items = drain(agent.prompt(SESSION, "half an answer"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Provider(_)),
        "R20: expected CoreError::Provider, got {error:?}"
    );
    assert_eq!(
        source_text(&error).as_deref(),
        Some("stream exploded"),
        "R20: source() carries the provider's own error text"
    );
    assert_eq!(
        probe.started(),
        1,
        "R20: no further provider call after a stream failed"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("half an answer"),
            assistant(vec![text("some arrived")], Some(StopReason::Error)),
        ],
        "R20: the partial is recorded as one message, not one per delta, and carries no reasoning block"
    );
    assert!(
        seen.lock().expect("seen").is_empty(),
        "R20: dispatch waits for Completed, so a failed round runs nothing"
    );
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::ToolCall { .. }))),
        "R20: nothing from a failed round appears as Event::ToolCall"
    );
    // Deltas already forwarded are not re-emitted, and the partial is not replayed as an answer.
    assert_stream(
        "R20",
        &items,
        &[
            Event::Thinking("half a thought".into()),
            Event::Text("some ".into()),
            Event::Text("arrived".into()),
        ],
    );
}

/// R20: a round that yielded a call before its `Err` records no tool result — the call arrived, and
/// dispatch still waits for `Completed`.
#[test]
fn failed_round_with_a_call_records_no_result_R20() {
    let provider = ScriptedProvider::new(vec![Round::failing(vec![
        ev(ProviderEvent::Text("working".into())),
        ev(ProviderEvent::ToolCall(raw_call("c1", "echo", json!({})))),
        fail("stream exploded"),
    ])]);
    let (echo, seen) = EchoTool::new("echo");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let items = drain(agent.prompt(SESSION, "call then boom"));

    assert!(
        matches!(terminal_error(&items), CoreError::Provider(_)),
        "R20: expected CoreError::Provider, got {items:?}"
    );
    assert!(seen.lock().expect("seen").is_empty(), "R20: no dispatch");
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("call then boom"),
            assistant(vec![text("working")], Some(StopReason::Error)),
        ],
        "R20: the partial carries only what arrived as text — a replayed call with no result is a \
         request every provider rejects"
    );
}

/// R20: a stream that ends without ever reporting `Completed` is the same failed round, with core
/// authoring the failure text. `Ok(None)` is never a way to end a round, so no `Answer` appears.
#[test]
fn stream_ending_without_completed_is_a_failed_round_R20() {
    let provider = ScriptedProvider::new(vec![Round::without_completed(vec![ev(
        ProviderEvent::Text("trailing off".into()),
    )])]);
    let probe = provider.probe();
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "fade out"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Provider(_)),
        "R20: expected CoreError::Provider, got {error:?}"
    );
    assert_eq!(
        source_text(&error).as_deref(),
        Some("provider stream ended without a completed message"),
        "R20: core authors this text itself, so it is asserted exactly"
    );
    assert_eq!(probe.started(), 1, "R20: no further provider call");
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::Answer { .. }))),
        "R20: Ok(None) cannot produce an Answer: {items:?}"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("fade out"),
            assistant(vec![text("trailing off")], Some(StopReason::Error)),
        ],
        "R20: the partial is recorded exactly as for a provider error"
    );
}

/// R20, the store's turn: persisting the partial can itself fail, and then the write owns the
/// outcome — `Err(CoreError::Storage)`, not `Provider`, with no further provider call.
#[test]
fn failing_to_persist_the_partial_reports_storage_R20() {
    let store = FailingStore::new().fail_append([1]);
    let provider = ScriptedProvider::new(vec![Round::failing(vec![
        ev(ProviderEvent::Text("partial".into())),
        fail("stream exploded"),
    ])]);
    let probe = provider.probe();
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "unwritable partial"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Storage(_)),
        "R20: a round that failed for provider reasons and then could not write its partial reports \
         the write, got {error:?}"
    );
    assert_eq!(
        source_text(&error).as_deref(),
        Some("append 1 refused by test"),
        "R20: the store's own text is what surfaces"
    );
    assert_eq!(probe.started(), 1, "R20: no further provider call");
    assert_eq!(
        transcript(&agent, SESSION),
        vec![user("unwritable partial")],
        "R20: the partial whose append failed is not in the transcript"
    );
}
