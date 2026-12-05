//! Tool dispatch: name matching, concurrency, ordering, and what comes back (R3, R4, R6, R7, R8,
//! R13, R14, R26).
use super::util::*;

/// R3: two identical concurrency-witnessing tools in one round. Each appends `start` on its first
/// poll, parks once with an immediate wake-up, then appends `end`. Dispatched together, the log is
/// `start, start, end, end`; a serial dispatcher appends both markers of one call before the other
/// call appends anything, whichever order it runs them in. No timer, and no task is spawned (R22).
#[test]
fn calls_in_one_round_are_dispatched_together_R3() {
    let log = Log::new();
    let [first, second] = OverlapTool::pair("witness", &log, 2);
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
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
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![first, second],
    );
    let items = drain(agent.prompt(SESSION, "run both"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R3: turn did not answer: {items:?}"
    );
    assert_eq!(
        log.entries(),
        vec!["start", "start", "end", "end"],
        "R3: both calls must be polled before either finishes"
    );
}

/// R3: the results are appended in the model's call order, not the order the tools finished in.
/// This needs an asymmetric pair — two tools that finish in poll order would order correctly even
/// under a dispatcher that appends as calls complete — so the second call is the one that finishes
/// first, and the transcript still reads first-then-second.
#[test]
fn tool_results_are_recorded_in_call_order_not_completion_order_R3() {
    let log = Log::new();
    let [first, second] = YieldTool::reversed_pair("w", &log);
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
                ev(ProviderEvent::ToolCall(raw_call(
                    "c1",
                    "w-first",
                    json!({}),
                ))),
                ev(ProviderEvent::ToolCall(raw_call(
                    "c2",
                    "w-second",
                    json!({}),
                ))),
            ],
            assistant(
                vec![
                    call("c1", "w-first", json!({})),
                    call("c2", "w-second", json!({})),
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
    let items = drain(agent.prompt(SESSION, "out of order"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R3: turn did not answer: {items:?}"
    );
    // Structural on purpose: both calls started before either finished (so the pair really ran
    // together), and the *second* call finished first. Asserting the exact log would additionally
    // mandate the order the two `start`s were appended, which R3 does not claim.
    assert_interleaved(&log.entries(), "w-second: end", "w-first: end");
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("out of order"),
            assistant(
                vec![
                    call("c1", "w-first", json!({})),
                    call("c2", "w-second", json!({})),
                ],
                Some(StopReason::ToolUse)
            ),
            tool_result("c1", "w-first: done"),
            tool_result("c2", "w-second: done"),
            assistant(vec![text("done")], Some(StopReason::EndTurn)),
        ],
        "R3: results answer the calls in the order the model made them"
    );
}

/// R3: dispatch is by exact string equality between `ToolCall.name` and `Tool::spec().name`, and the
/// tool receives the call's `args` value exactly once. The closest registered name is not a match.
#[test]
fn dispatch_matches_the_name_exactly_and_hands_over_the_args_once_R3() {
    let (echo, seen) = EchoTool::new("echo");
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "c1",
                "echo",
                json!({"a": 1, "b": [2, 3]}),
            )))],
            assistant(
                vec![call("c1", "echo", json!({"a": 1, "b": [2, 3]}))],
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
        vec![echo],
    );
    drain_ok("R3", agent.prompt(SESSION, "echo these"));

    assert_eq!(
        seen.lock().expect("seen").clone(),
        vec![json!({"a": 1, "b": [2, 3]})],
        "R3: the tool gets the call's args, once"
    );

    // Second half: a name one character off must not match. Distinct ids because the test now holds
    // two providers and two agents at once.
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "n1",
                "echo-o",
                json!({}),
            )))],
            assistant(
                vec![call("n1", "echo-o", json!({}))],
                Some(StopReason::ToolUse),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("done".into()))],
            assistant(vec![text("done")], Some(StopReason::EndTurn)),
        ),
    ]);
    let (echo2, seen2) = EchoTool::new("echo");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo2],
    );
    let items = drain(agent.prompt(SESSION, "near miss"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R3: an unmatched name must not end the turn: {items:?}"
    );
    assert!(
        seen2.lock().expect("seen").is_empty(),
        "R3: `echo-o` is not `echo`; matching is exact"
    );
}

/// R3: the first registered match wins. Two tools named `dup`, the first answering `first`, so the
/// result content says which one ran.
#[test]
fn first_registered_match_wins_R3() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "c1",
                "dup",
                json!({}),
            )))],
            assistant(
                vec![call("c1", "dup", json!({}))],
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
        vec![
            NamedTool::new("dup", "first"),
            NamedTool::new("dup", "second"),
        ],
    );
    drain_ok("R3", agent.prompt(SESSION, "which one"));

    let stored = transcript(&agent, SESSION);
    let ContentBlock::Text(answer) = &stored[2].content[0] else {
        panic!("R3: expected a text tool result, got {:?}", stored[2]);
    };
    assert_eq!(answer, "first", "R3: the first registration must win");
}

/// R3: core does not deduplicate ids. Two calls sharing an id get two results carrying it. Asserted
/// on the stored `Role::Tool` messages, which is where R3 puts it — pairing an event stream on a
/// duplicated id is not observable.
#[test]
fn duplicate_call_ids_get_two_results_carrying_the_same_id_R3() {
    let (echo, seen) = EchoTool::new("echo");
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
                ev(ProviderEvent::ToolCall(raw_call(
                    "same",
                    "echo",
                    json!({"n": 1}),
                ))),
                ev(ProviderEvent::ToolCall(raw_call(
                    "same",
                    "echo",
                    json!({"n": 2}),
                ))),
            ],
            assistant(
                vec![
                    call("same", "echo", json!({"n": 1})),
                    call("same", "echo", json!({"n": 2})),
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
        vec![echo],
    );
    drain_ok("R3", agent.prompt(SESSION, "twice the same id"));

    let stored = transcript(&agent, SESSION);
    let results: Vec<(&Option<String>, Vec<ContentBlock>)> = stored
        .iter()
        .filter(|message| message.role == Role::Tool)
        .map(|message| (&message.tool_call_id, message.content.clone()))
        .collect();
    assert_eq!(
        results,
        vec![
            (&Some("same".to_string()), vec![text("ok({\"n\":1})")]),
            (&Some("same".to_string()), vec![text("ok({\"n\":2})")]),
        ],
        "R3: two calls, two results, both carrying the id the provider used"
    );
    assert_eq!(seen.lock().expect("seen").len(), 2);
}

/// R3: a `Length` round's calls are rejected rather than executed — every call gets exactly
/// `truncated answer: tool call not executed`, a registered tool is not invoked, both events still
/// fire, and the loop re-asks because the round did call for tools.
#[test]
fn length_round_fails_its_tool_calls_without_running_them_R3() {
    let provider = ScriptedProvider::new(vec![
        Round::truncated(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "c1",
                "echo",
                json!({}),
            )))],
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::Length),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("recovered".into()))],
            assistant(vec![text("recovered")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let (echo, seen) = EchoTool::new("echo");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let items = drain(agent.prompt(SESSION, "cut off"));

    assert_stream(
        "R3",
        &items,
        &[
            Event::ToolCall(raw_call("c1", "echo", json!({}))),
            Event::ToolResult {
                id: "c1".into(),
                content: "truncated answer: tool call not executed".into(),
            },
            Event::Text("recovered".into()),
            Event::Answer {
                text: "recovered".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
    assert!(
        seen.lock().expect("seen").is_empty(),
        "R3: a truncated round must not execute its calls"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("cut off"),
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::Length)
            ),
            tool_result("c1", "truncated answer: tool call not executed"),
            assistant(vec![text("recovered")], Some(StopReason::EndTurn)),
        ],
        "R3: the round still asked for calls, so the loop re-asks"
    );
    assert_eq!(
        probe.started(),
        2,
        "R3: a truncated round continues the loop"
    );
}

/// R3 and R7 in the same fixture: `Length`'s text wins over R7's, because a truncated round never
/// looks the name up.
#[test]
fn length_text_wins_over_unknown_tool_text_R3() {
    let provider = ScriptedProvider::new(vec![
        Round::truncated(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "c1",
                "missing",
                json!({}),
            )))],
            assistant(
                vec![call("c1", "missing", json!({}))],
                Some(StopReason::Length),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("ok".into()))],
            assistant(vec![text("ok")], Some(StopReason::EndTurn)),
        ),
    ]);
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "truncated and unknown"));

    let events = events_of(&items);
    let content: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            Event::ToolResult { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        content,
        vec!["truncated answer: tool call not executed"],
        "R3: the name was never looked up, so truncation's rejection is what the model reads"
    );
}

/// R26: one registered tool named twice in one round, by two calls carrying different `args`. Both
/// calls dispatch, each entry gets its own call's `args`, and two `Role::Tool` results are stored in
/// call order. `ScheduledTool` parks per call — the first parks longer, so it finishes last — which
/// makes the stored order a real claim: an implementation that resolved names to an index and ran one
/// future per registration answers one call and drops the other (it cannot clone ownership into a
/// second future), and one that appended as calls completed stores second-then-first.
#[test]
fn one_registered_tool_named_twice_in_a_round_dispatches_both_calls_R26() {
    let (scheduled, seen) = ScheduledTool::new("sched");
    // Distinct, non-symmetric `args`: `parks` schedules the completion order, and the `n`/`k` fields
    // let the assertion tell one call's arguments from the other's.
    let first_args = json!({ "parks": 3, "n": 1 });
    let second_args = json!({ "parks": 1, "k": 2 });
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
                ev(ProviderEvent::ToolCall(raw_call(
                    "c1",
                    "sched",
                    first_args.clone(),
                ))),
                ev(ProviderEvent::ToolCall(raw_call(
                    "c2",
                    "sched",
                    second_args.clone(),
                ))),
            ],
            assistant(
                vec![
                    call("c1", "sched", first_args.clone()),
                    call("c2", "sched", second_args.clone()),
                ],
                Some(StopReason::ToolUse),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("done".into()))],
            assistant(vec![text("done")], Some(StopReason::EndTurn)),
        ),
    ]);
    // One registration only — that is the whole point of the id.
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![scheduled],
    );
    let items = drain(agent.prompt(SESSION, "call the same tool twice"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R26: a round naming one tool twice must answer, not error: {items:?}"
    );

    // Entered exactly twice, once per call, and each call's `args` handed to exactly one entry.
    // Compared as a multiset, not a sequence: R26 says each entry receives the args of *its own*
    // call, and says nothing about the order the two entries are entered in — a dispatcher that
    // polled the second call first would satisfy R26 and fail a sequence comparison here. `[first,
    // first]`, the signature of a round that ran one call's future twice, is still rejected.
    let entered = seen.lock().expect("seen").clone();
    assert_eq!(entered.len(), 2, "R26: one entry per call, got {entered:?}");
    for expected in [&first_args, &second_args] {
        assert_eq!(
            entered.iter().filter(|args| *args == expected).count(),
            1,
            "R26: exactly one entry saw {expected}, entries were {entered:?}"
        );
    }

    // Two results, in the model's call order, each answering its own call with what *that* entry
    // returned. Content is compared to the recorded args, so a dispatcher that ran the first entry's
    // future twice, or answered c2 with c1's arguments, fails here.
    let stored = transcript(&agent, SESSION);
    let results: Vec<(&Option<String>, Vec<ContentBlock>)> = stored
        .iter()
        .filter(|message| message.role == Role::Tool)
        .map(|message| (&message.tool_call_id, message.content.clone()))
        .collect();
    assert_eq!(
        results,
        vec![
            (
                &Some("c1".to_string()),
                vec![text(&ScheduledTool::answered(&first_args))]
            ),
            (
                &Some("c2".to_string()),
                vec![text(&ScheduledTool::answered(&second_args))]
            ),
        ],
        "R26: two Role::Tool results, paired with their own calls, stored in call order"
    );

    // The event stream agrees with the store, and shows both calls announced before either result.
    assert_stream(
        "R26",
        &items,
        &[
            Event::ToolCall(raw_call("c1", "sched", first_args.clone())),
            Event::ToolCall(raw_call("c2", "sched", second_args.clone())),
            Event::ToolResult {
                id: "c1".into(),
                content: ScheduledTool::answered(&first_args),
            },
            Event::ToolResult {
                id: "c2".into(),
                content: ScheduledTool::answered(&second_args),
            },
            Event::Text("done".into()),
            Event::Answer {
                text: "done".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
}

/// R4: the result is a `Role::Tool` message answering the call it came from, and the
/// `Event::ToolResult` for that call carries the same text the store holds.
#[test]
fn tool_result_answers_the_call_it_came_from_R4() {
    let (echo, _) = EchoTool::new("echo");
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "call-42",
                "echo",
                json!({"x": 7}),
            )))],
            assistant(
                vec![call("call-42", "echo", json!({"x": 7}))],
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
        vec![echo],
    );
    let items = drain(agent.prompt(SESSION, "answer me"));

    let events = events_of(&items);
    let event_content: Vec<(&str, &str)> = events
        .iter()
        .filter_map(|event| match event {
            Event::ToolResult { id, content } => Some((id.as_str(), content.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        event_content,
        vec![("call-42", "ok({\"x\":7})")],
        "R4: the event carries the call's id and the tool's answer"
    );

    let stored = transcript(&agent, SESSION);
    let results: Vec<&Message> = stored
        .iter()
        .filter(|message| message.role == Role::Tool)
        .collect();
    assert_eq!(results.len(), 1, "R4: exactly one result for one call");
    assert_eq!(
        results[0].tool_call_id,
        Some("call-42".to_string()),
        "R4: the id is the one the provider put on the call"
    );
    assert_eq!(
        results[0].content,
        vec![text("ok({\"x\":7})")],
        "R4: one Text block with what the tool returned"
    );
    assert_eq!(results[0].stop, None, "R4: a result reports no stop reason");
    assert_eq!(
        results[0].content[0],
        events[1..]
            .iter()
            .find_map(|event| match event {
                Event::ToolResult { content, .. } => Some(text(content)),
                _ => None,
            })
            .expect("R4: a ToolResult event"),
        "R4: event and store never disagree about what a tool answered"
    );
}

/// R6: every registered tool appears in `tools`, in registration order, on every request.
#[test]
fn provider_sees_every_registered_tool_in_order_R6() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::ToolCall(raw_call("c1", "b", json!({}))))],
            assistant(vec![call("c1", "b", json!({}))], Some(StopReason::ToolUse)),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("done".into()))],
            assistant(vec![text("done")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let (a, _) = EchoTool::new("a");
    let (z, _) = EchoTool::new("z");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![z, a],
    );
    drain_ok("R6", agent.prompt(SESSION, "list your tools"));

    let requests = probe.requests();
    assert_eq!(requests.len(), 2, "R6: both rounds carry the tool list");
    for request in &requests {
        let names: Vec<&str> = request
            .tools
            .iter()
            .map(|spec| spec.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec!["z", "a"],
            "R6: tools arrive in registration order, not sorted and not by call order"
        );
    }
}

/// R6: two registrations under one name yield two `ToolSpec` entries, told apart by the fields they
/// carry. The one whose `parameters` say `first` is registered first.
#[test]
fn two_registrations_under_one_name_yield_two_specs_R6() {
    let provider = ScriptedProvider::answers("done");
    let probe = provider.probe();
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![
            NamedTool::new("dup", "first"),
            NamedTool::new("dup", "second"),
        ],
    );
    drain_ok("R6", agent.prompt(SESSION, "specs please"));

    let request = probe.requests().remove(0);
    let specs: Vec<(&str, &str)> = request
        .tools
        .iter()
        .map(|spec| (spec.name.as_str(), spec.description.as_str()))
        .collect();
    assert_eq!(
        specs,
        vec![("dup", "tag first"), ("dup", "tag second")],
        "R6: one entry per registration, distinguished by what they carry"
    );
    let params: Vec<&str> = request
        .tools
        .iter()
        .map(|spec| spec.parameters["tag"].as_str().unwrap_or("<none>"))
        .collect();
    assert_eq!(
        params,
        vec!["first", "second"],
        "R6: registration order is observable through the entries themselves"
    );
}

/// R7: a call naming no registered tool is answered with exactly `no such tool: <name>`, and no tool
/// runs for it.
#[test]
fn call_naming_no_registered_tool_is_answered_with_an_error_R7() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "c1",
                "ghost",
                json!({}),
            )))],
            assistant(
                vec![call("c1", "ghost", json!({}))],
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
    let items = drain(agent.prompt(SESSION, "call a ghost"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R7: an unknown name must not end the turn: {items:?}"
    );
    assert!(
        seen.lock().expect("seen").is_empty(),
        "R7: no registered tool is invoked for an unknown name"
    );
    let stored = transcript(&agent, SESSION);
    let results: Vec<&Message> = stored
        .iter()
        .filter(|message| message.role == Role::Tool)
        .collect();
    assert_eq!(
        results.len(),
        1,
        "R7: the unknown call still gets exactly one result"
    );
    assert_eq!(
        results[0].tool_call_id,
        Some("c1".to_string()),
        "R7: the result answers that call id"
    );
    assert_eq!(
        results[0].content,
        vec![text("no such tool: ghost")],
        "R7: exact text"
    );
}

/// R8: a tool returning `Err` produces a result carrying the error's `Display` text.
#[test]
fn failing_tool_is_answered_with_its_error_text_R8() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "c1",
                "boom",
                json!({}),
            )))],
            assistant(
                vec![call("c1", "boom", json!({}))],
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
        vec![FailTool::new("boom", "disk on fire")],
    );
    let items = drain(agent.prompt(SESSION, "run the failing tool"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R8: a tool error is fed back, it does not end the turn: {items:?}"
    );
    let stored = transcript(&agent, SESSION);
    let results: Vec<&Message> = stored
        .iter()
        .filter(|message| message.role == Role::Tool)
        .collect();
    assert_eq!(results.len(), 1, "R8: one result for one call");
    assert_eq!(
        results[0].content,
        vec![text("disk on fire")],
        "R8: the tool's error Display text is the result content"
    );
    assert_eq!(
        results[0].tool_call_id,
        Some("c1".to_string()),
        "R8: the failure still answers the call it came from"
    );
}

/// R13: an agent with no tools sends an empty `tools` list on every request.
#[test]
fn agent_with_no_tools_sends_an_empty_tool_list_R13() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::Text("a".into()))],
            assistant(vec![text("a")], Some(StopReason::EndTurn)),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("b".into()))],
            assistant(vec![text("b")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);

    drain_ok("R13", agent.prompt(SESSION, "first"));
    drain_ok("R13", agent.prompt(SESSION, "second"));

    let requests = probe.requests();
    assert_eq!(requests.len(), 2, "R13: both turns recorded a request");
    for request in &requests {
        assert!(
            request.tools.is_empty(),
            "R13: an agent with no tools sends {:?}, expected none",
            request.tools
        );
    }
}

/// R14: neither an unknown tool name nor a failing tool ends the turn — the provider is asked again
/// and the stream reaches `Answer`.
#[test]
fn tool_call_failure_does_not_end_the_turn_R14() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
                ev(ProviderEvent::ToolCall(raw_call("c1", "ghost", json!({})))),
                ev(ProviderEvent::ToolCall(raw_call("c2", "boom", json!({})))),
            ],
            assistant(
                vec![
                    call("c1", "ghost", json!({})),
                    call("c2", "boom", json!({})),
                ],
                Some(StopReason::ToolUse),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("survived".into()))],
            assistant(vec![text("survived")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![FailTool::new("boom", "disk on fire")],
    );
    let items = drain(agent.prompt(SESSION, "both ways to fail a call"));

    assert_eq!(
        probe.started(),
        2,
        "R14: the provider is asked again after the failing round"
    );
    assert_stream(
        "R14",
        &items,
        &[
            Event::ToolCall(raw_call("c1", "ghost", json!({}))),
            Event::ToolCall(raw_call("c2", "boom", json!({}))),
            Event::ToolResult {
                id: "c1".into(),
                content: "no such tool: ghost".into(),
            },
            Event::ToolResult {
                id: "c2".into(),
                content: "disk on fire".into(),
            },
            Event::Text("survived".into()),
            Event::Answer {
                text: "survived".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
}
