//! Turns: what a consumer sees, what the transcript keeps, and when a turn does any work at all.
//! R1, R2, R17, R18, R21.
use crate::util::*;

/// R1: a provider answer with no tool calls ends the turn.
///
/// Four things from one turn: the deltas arrive in order and unchanged; the stream's last item is
/// `Answer`, whose text is the `Completed` message's `Text` blocks concatenated (never the deltas);
/// exactly one provider call and no tool run; and the assistant message is already in the store by
/// the time `Answer` is seen, so a consumer reading the store on `Answer` cannot race the loop.
#[test]
fn provider_answer_with_no_tool_calls_ends_the_turn_R1() {
    let provider = ScriptedProvider::new(vec![Round::answered(
        vec![
            ev(ProviderEvent::Text("Hel".into())),
            ev(ProviderEvent::Text("lo ".into())),
            ev(ProviderEvent::Text("wor".into())),
        ],
        assistant(
            vec![text("Hello "), text("world")],
            Some(StopReason::EndTurn),
        ),
    )]);
    let probe = provider.probe();
    let (spy, spy_hits) = SpyTool::new("never-called");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![spy],
    );
    let items = drain(agent.prompt(SESSION, "Say hello"));

    assert_stream(
        "R1",
        &items,
        &[
            Event::Text("Hel".into()),
            Event::Text("lo ".into()),
            Event::Text("wor".into()),
            Event::Answer {
                text: "Hello world".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
    assert_eq!(*spy_hits.lock().expect("hits"), 0, "R1: no tool may run");
    assert_eq!(
        probe.started(),
        1,
        "R1: an answer with no calls asks the provider exactly once"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("Say hello"),
            assistant(
                vec![text("Hello "), text("world")],
                Some(StopReason::EndTurn)
            ),
        ],
        "R1: core appends before emitting, so the answer is stored by the time Answer arrives"
    );
}

/// R1, second half of the same heading: `Answer.text` is the reported message's `Text` blocks
/// concatenated, so a message that reports none yields an empty answer rather than the deltas.
#[test]
fn answer_text_is_the_reported_message_not_the_deltas_R1() {
    let provider = ScriptedProvider::new(vec![Round::answered(
        vec![
            ev(ProviderEvent::Text("streamed ".into())),
            ev(ProviderEvent::Text("text".into())),
        ],
        // The provider streamed text but reported a message whose only block is reasoning.
        assistant(
            vec![reasoning("thought about it", Some("sig"), false)],
            Some(StopReason::EndTurn),
        ),
    )]);
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "Think, say nothing"));

    let (answer, stop) = answer_of(&items);
    assert_eq!(
        answer,
        String::new(),
        "R1: no Text blocks means an empty answer"
    );
    assert_eq!(stop, StopReason::EndTurn);
    assert_stream(
        "R1",
        &items,
        &[
            Event::Text("streamed ".into()),
            Event::Text("text".into()),
            Event::Answer {
                text: String::new(),
                stop: StopReason::EndTurn,
            },
        ],
    );
}

/// R2: the session records every message the turn produces, in order, one append per completed
/// message — never one per delta.
#[test]
fn session_records_every_message_in_order_R2() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
                ev(ProviderEvent::Thinking("mulling ".into())),
                ev(ProviderEvent::Text("working ".into())),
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
            vec![ev(ProviderEvent::Text("done".into()))],
            assistant(vec![text("done")], Some(StopReason::EndTurn)),
        ),
    ]);
    let (echo, seen) = EchoTool::new("echo");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let items = drain(agent.prompt(SESSION, "go"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R2: turn did not end with Answer: {items:?}"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("go"),
            assistant(
                vec![
                    call("c1", "echo", json!({"n": 1})),
                    call("c2", "echo", json!({"n": 2})),
                ],
                Some(StopReason::ToolUse)
            ),
            tool_result("c1", "ok({\"n\":1})"),
            tool_result("c2", "ok({\"n\":2})"),
            assistant(vec![text("done")], Some(StopReason::EndTurn)),
        ],
        "R2: prompt, then each round's message followed by its results in call order, then the answer"
    );
    assert_eq!(
        transcript(&agent, SESSION).len(),
        5,
        "R2: four streamed deltas are not four rows"
    );
    assert_eq!(seen.lock().expect("seen").len(), 2);
}

/// R2, the no-tool case: a successful turn that used no tools records exactly two messages.
#[test]
fn turn_that_used_no_tools_records_exactly_two_messages_R2() {
    let provider = ScriptedProvider::answers("just text");
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "hello"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R2: expected Answer, got {items:?}"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("hello"),
            assistant(vec![text("just text")], Some(StopReason::EndTurn)),
        ],
        "R2: prompt then answer, nothing else"
    );
}

/// R17: nothing core appends writes `Role::System` or `Role::Developer`. Asserted on both sides: no
/// recorded message carries one, and on a session with no history the provider's first request is the
/// user prompt alone — the absence of a synthesised standing instruction, not of stored history.
#[test]
fn loop_never_synthesises_a_system_or_developer_message_R17() {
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
            vec![ev(ProviderEvent::Text("fin".into()))],
            assistant(vec![text("fin")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let (echo, _) = EchoTool::new("echo");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let items = drain(agent.prompt(SESSION, "only me"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R17: turn did not answer: {items:?}"
    );
    for message in transcript(&agent, SESSION) {
        assert!(
            !matches!(message.role, Role::System | Role::Developer),
            "R17: core synthesised a {:?} message: {message:?}",
            message.role
        );
    }
    let first = probe
        .requests()
        .first()
        .expect("R17: provider was never asked")
        .clone();
    assert_eq!(
        first.messages,
        vec![user("only me")],
        "R17: first request on a session with no history holds the prompt and nothing else"
    );
}

/// R18: a second turn on an append-log session replays the stored history — the transcript the first
/// turn left, plus the new prompt, in order.
#[test]
fn second_turn_replays_the_stored_history_R18() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::Text("first".into()))],
            assistant(vec![text("first")], Some(StopReason::EndTurn)),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("second".into()))],
            assistant(vec![text("second")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);

    drain_ok("R18", agent.prompt(SESSION, "turn one"));
    drain_ok("R18", agent.prompt(SESSION, "turn two"));

    let requests = probe.requests();
    assert_eq!(requests.len(), 2, "R18: one request per turn");
    assert_eq!(
        requests[1].messages,
        vec![
            user("turn one"),
            assistant(vec![text("first")], Some(StopReason::EndTurn)),
            user("turn two"),
        ],
        "R18: the second turn sends the transcript the first left, plus the new prompt"
    );
}

/// R21: `prompt` does no work until the stream is first polled. Dropping a stream that was never
/// polled appends nothing at all — not even the user prompt — and asks the provider nothing.
#[test]
fn never_polled_turn_appends_nothing_R21() {
    let provider = ScriptedProvider::answers("should never run");
    let probe = provider.probe();
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);

    let stream = agent.prompt(SESSION, "I will not be read");
    drop(stream);

    assert_eq!(
        transcript(&agent, SESSION),
        Vec::<Message>::new(),
        "R21: the never-polled case is the only abandonment that leaves the transcript empty"
    );
    assert_eq!(
        probe.started(),
        0,
        "R21: a turn nobody polled asks the provider for nothing"
    );
}

/// R21: dropping a stream mid-turn stops the provider. The provider stream core held is dropped
/// (its `Drop` guard witnesses it), the prompt and the completed round stay recorded, and the round
/// cut short records nothing — the asymmetry with R20, which persists a partial because core was
/// still driving when that round failed.
#[test]
fn abandoned_turn_keeps_completed_rounds_and_records_no_partial_R21() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
                ev(ProviderEvent::Text("one".into())),
                ev(ProviderEvent::ToolCall(raw_call("c1", "echo", json!({})))),
            ],
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("two".into()))],
            assistant(vec![text("two")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let (echo, _) = EchoTool::new("echo");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );

    let seen = block_on(async {
        let mut stream = agent.prompt(SESSION, "half a turn");
        let mut items = Vec::new();
        // Drain through the first round's result, then one item from the second round: the round that
        // gets abandoned has streamed but not completed.
        while let Some(item) = stream.next().await {
            let is_result = matches!(item, Ok(Event::ToolResult { .. }));
            items.push(item);
            if is_result {
                let next = stream.next().await;
                assert!(
                    next.is_some(),
                    "R21: the second round yielded no item to abandon on"
                );
                items.extend(next);
                break;
            }
        }
        let seen: Vec<Event> = items
            .into_iter()
            .map(|item| item.expect("R21: abandoned turn yielded an error"))
            .collect();
        drop(stream);
        seen
    });

    assert_eq!(
        seen,
        vec![
            Event::Text("one".into()),
            Event::ToolCall(raw_call("c1", "echo", json!({}))),
            Event::ToolResult {
                id: "c1".into(),
                content: "ok({})".into()
            },
            Event::Text("two".into()),
        ],
        "R21: items seen before the drop"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("half a turn"),
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse)
            ),
            tool_result("c1", "ok({})"),
        ],
        "R21: prompt and the completed round stay; the round cut short by the drop records nothing"
    );
    assert_eq!(
        probe.started(),
        2,
        "R21: the abandoned round was asked for, and produced nothing"
    );
    // Both rounds handed over a stream and exactly two exist, so this counts rather than floors: the
    // in-flight one goes when the turn's stream is dropped.
    assert_eq!(
        probe.dropped(),
        2,
        "R21: dropping the turn drops the provider stream it was holding"
    );
    assert!(
        !transcript(&agent, SESSION).iter().any(|message| message
            .content
            .iter()
            .any(|block| matches!(block, ContentBlock::Text(t) if t.as_str() == "two"))),
        "R21: a dropped round must not be recorded half-written"
    );
}
