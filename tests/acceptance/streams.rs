//! R19: a turn is a stream that ends once, with `Answer` or exactly one `Err`, and its event stream
//! agrees with the transcript.
use crate::util::*;

/// R19: every `ProviderEvent::Text` reaches the consumer as an `Event::Text` with its text unchanged,
/// in order; so does every `ProviderEvent::Thinking`. The turn ends with `Answer`, which carries the
/// answering round's reported text and stop, and nothing follows it.
#[test]
fn deltas_arrive_in_order_and_the_stream_ends_with_answer_R19() {
    let provider = ScriptedProvider::new(vec![Round::answered(
        vec![
            ev(ProviderEvent::Thinking("think one".into())),
            ev(ProviderEvent::Text("text one".into())),
            ev(ProviderEvent::Thinking("think two".into())),
            ev(ProviderEvent::Text("text two".into())),
        ],
        assistant(
            vec![text("text "), text("two"), text(" reported")],
            Some(StopReason::EndTurn),
        ),
    )]);
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "stream both kinds"));

    assert_stream(
        "R19",
        &items,
        &[
            Event::Thinking("think one".into()),
            Event::Text("text one".into()),
            Event::Thinking("think two".into()),
            Event::Text("text two".into()),
            // Concatenation of the reported message's Text blocks, not of the deltas.
            Event::Answer {
                text: "text two reported".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
    assert_eq!(only_answer_count(&items), 1, "R19: one Answer, never two");
}

/// R19 and R2 in the same fixture, on purpose: the `EndTurn` substitution belongs to the *event*
/// alone, so an `_R19` assertion on the event and an `_R2` assertion on the stored message
/// legitimately disagree about `stop` and neither is wrong.
#[test]
fn answer_substitutes_end_turn_while_the_stored_message_keeps_none_R19() {
    let provider = ScriptedProvider::new(vec![Round::answered(
        vec![ev(ProviderEvent::Text("reported".into()))],
        assistant(vec![text("reported")], None),
    )]);
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "no stop reason reported"));

    let (answer, stop) = answer_of(&items);
    assert_eq!(answer, "reported");
    assert_eq!(
        stop,
        StopReason::EndTurn,
        "R19: a round that reported no stop yields EndTurn on the event"
    );
    let stored = transcript(&agent, SESSION);
    assert_eq!(
        stored[1].stop, None,
        "R2: the stored message keeps the round as reported — the substitution is the event's"
    );
}

/// R19: every call that reaches dispatch is announced as `Event::ToolCall` with its arguments whole,
/// all of them before the first `Event::ToolResult`, and the results arrive in call order carrying
/// their call's id — an unknown name carrying R7's text. An event stream never shows a result for a
/// call it has not shown.
#[test]
fn every_call_is_announced_before_any_result_R19() {
    let log = Log::new();
    let [first, second] = OverlapTool::pair("echo", &log, 2);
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
                ev(ProviderEvent::ToolCall(raw_call("c3", "ghost", json!({})))),
            ],
            assistant(
                vec![
                    call("c1", "echo", json!({"n": 1})),
                    call("c2", "echo", json!({"n": 2})),
                    call("c3", "ghost", json!({})),
                ],
                Some(StopReason::ToolUse),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("done".into()))],
            assistant(vec![text("done")], Some(StopReason::EndTurn)),
        ),
    ]);
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![first, second],
    );
    let items = drain(agent.prompt(SESSION, "three calls"));

    let events = events_of(&items);
    let announced: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| matches!(event, Event::ToolCall { .. }))
        .map(|(index, _)| index)
        .collect();
    let first_result = events
        .iter()
        .position(|event| matches!(event, Event::ToolResult { .. }))
        .expect("R19: results follow the announcements");
    assert!(
        announced.iter().all(|index| *index < first_result),
        "R19: a result appeared before every call was announced: {}",
        show_all(&events)
    );
    assert_eq!(
        events[first_result..].iter().take(3).collect::<Vec<_>>(),
        vec![
            &Event::ToolResult {
                id: "c1".into(),
                content: "echo: done".into()
            },
            &Event::ToolResult {
                id: "c2".into(),
                content: "echo: done".into()
            },
            &Event::ToolResult {
                id: "c3".into(),
                content: "no such tool: ghost".into()
            },
        ],
        "R19: results carry their call's id, in call order, and the unknown name carries R7's text"
    );
    // The announced calls carry the arguments the round reported, whole — not a partial parse.
    let announced_calls: Vec<ToolCall> = events
        .iter()
        .filter_map(|event| match event {
            Event::ToolCall(call) => Some(call.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        announced_calls,
        vec![
            raw_call("c1", "echo", json!({"n": 1})),
            raw_call("c2", "echo", json!({"n": 2})),
            raw_call("c3", "ghost", json!({})),
        ],
        "R19: Event::ToolCall arrives at dispatch with its arguments complete, in call order"
    );
    assert!(
        matches!(events.last(), Some(Event::Answer { .. })),
        "R19: the turn ends with Answer after its append: {}",
        show_all(&events)
    );
    // The announcements and the results describe the same calls the store holds.
    let stored: Vec<Message> = transcript(&agent, SESSION)
        .into_iter()
        .filter(|message| message.role == Role::Tool)
        .collect();
    let stored_ids: Vec<Option<String>> = stored
        .iter()
        .map(|message| message.tool_call_id.clone())
        .collect();
    assert_eq!(
        stored_ids,
        vec![
            Some("c1".to_string()),
            Some("c2".to_string()),
            Some("c3".to_string())
        ],
        "R19: transcript and event stream hold the same results"
    );
}

/// R19: a turn that ends in `Err` ends at that `Err` — exactly one, no `Answer`, nothing after it.
#[test]
fn a_turn_that_ends_in_err_ends_there_R19() {
    let provider = ScriptedProvider::new(vec![Round::failing(vec![
        ev(ProviderEvent::Text("so far".into())),
        fail("stream exploded"),
    ])]);
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "fail midway"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Provider(_)),
        "R19: expected one CoreError::Provider, got {error:?}"
    );
    assert_eq!(
        only_answer_count(&items),
        0,
        "R19: a turn that errored emits no Answer, and never both"
    );
    assert_ends_after_terminal("R19", &items);
}

/// R19: core stops polling a provider stream at its `Completed`. The stream carries an item after
/// `Completed` that a looping implementation would surface; nothing does.
#[test]
fn core_stops_polling_the_provider_stream_at_completed_R19() {
    struct Sentinel {
        seen: Arc<std::sync::Mutex<usize>>,
    }

    #[async_trait]
    impl Provider for Sentinel {
        async fn complete(
            &self,
            _req: &CompletionRequest,
        ) -> Result<BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError> {
            let seen = self.seen.clone();
            let items = vec![
                Ok(ProviderEvent::Text("done here".into())),
                Ok(ProviderEvent::Completed {
                    message: assistant(vec![text("done here")], Some(StopReason::EndTurn)),
                }),
                // Past the round's end: answering with these is R19's `Err(CoreError::Provider)`
                // path, so a core that keeps polling fails the stream assertions below.
                Err(boxed_err("polled past Completed")),
                Ok(ProviderEvent::Text("stale".into())),
            ];
            // Fully qualified: `futures` puts an `inspect` on both `StreamExt` and `FutureExt`, and
            // with both in scope the method call resolves to neither.
            Ok(Box::pin(futures::StreamExt::inspect(
                fstream::iter(items),
                move |_| {
                    *seen.lock().expect("seen") += 1;
                },
            )))
        }
    }

    let seen = Arc::new(std::sync::Mutex::new(0usize));
    let agent = build_agent(
        Sentinel { seen: seen.clone() },
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![],
    );
    let items = drain(agent.prompt(SESSION, "stop at completed"));

    assert_stream(
        "R19",
        &items,
        &[
            Event::Text("done here".into()),
            Event::Answer {
                text: "done here".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
    assert_eq!(
        *seen.lock().expect("seen"),
        2,
        "R19: core read the deltas and the Completed report, and no item past it"
    );
}

/// R19: orphans are possible only at the tail, and only from a `Storage` failure on a result's
/// append. A three-call round whose second append fails announces all three calls, stores and emits
/// only the first result, and every call from the failed one onward is a `ToolCall` with no result —
/// which is what `append` promising no mutation on `Err` buys.
#[test]
fn orphans_appear_only_at_the_tail_of_a_failed_result_append_R19() {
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
                ev(ProviderEvent::ToolCall(raw_call(
                    "c3",
                    "echo",
                    json!({"n": 3}),
                ))),
            ],
            assistant(
                vec![
                    call("c1", "echo", json!({"n": 1})),
                    call("c2", "echo", json!({"n": 2})),
                    call("c3", "echo", json!({"n": 3})),
                ],
                Some(StopReason::ToolUse),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("never reached".into()))],
            assistant(vec![text("never reached")], Some(StopReason::EndTurn)),
        ),
    ]);
    let (echo, _) = EchoTool::new("echo");
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![echo]);
    let items = drain(agent.prompt(SESSION, "three results, one unwritable"));

    assert!(
        matches!(terminal_error(&items), CoreError::Storage(_)),
        "R19: expected the failed append to end the turn, got {items:?}"
    );
    let announced: Vec<String> = items
        .iter()
        .filter_map(|item| match item {
            Ok(Event::ToolCall(call)) => Some(call.id.clone()),
            _ => None,
        })
        .collect();
    let emitted: Vec<String> = items
        .iter()
        .filter_map(|item| match item {
            Ok(Event::ToolResult { id, .. }) => Some(id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        announced,
        vec!["c1".to_string(), "c2".to_string(), "c3".to_string()],
        "R19: every call in the round is announced before its first result"
    );
    assert_eq!(
        emitted,
        vec!["c1".to_string()],
        "R19: only results whose appends succeeded are emitted"
    );
    let stored: Vec<String> = transcript(&agent, SESSION)
        .iter()
        .filter(|message| message.role == Role::Tool)
        .filter_map(|message| message.tool_call_id.clone())
        .collect();
    assert_eq!(
        stored, emitted,
        "R19: transcript and stream agree, which needs append's Err-leaves-the-session-unchanged \
         promise — a fake that pushed then failed would show a stored result with no event"
    );
}

fn only_answer_count(items: &[Result<Event, CoreError>]) -> usize {
    items
        .iter()
        .filter(|item| matches!(item, Ok(Event::Answer { .. })))
        .count()
}
