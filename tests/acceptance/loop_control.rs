//! The loop itself: what makes it re-ask, and the provider-call budget (R5, R9, R24).
use crate::util::*;

/// R5: the loop re-asks until a round asks for no tool calls. Two provider calls for a
/// ask-then-answer provider, and the second request is exactly the transcript at that moment —
/// prompt, first round's assistant message, its result, in that order.
///
/// "At that moment" is the provider call, so the witness is read there, not after the drain:
/// `SharedStore`'s state sits behind an `Arc` the test also holds (see its doc comment), and
/// `ProviderProbe::set_on_request` reads it inside `Provider::complete`, per request. A read made
/// after `drain` shows the *finished* turn — 4 messages here, because the answering assistant
/// message is in by then — and could not be equal to a request that predates it. The exact-content
/// assertion below is kept alongside the request-time equality on purpose: equality with the store
/// alone would be satisfied by a core that sent an empty `messages` to a store that read empty, so
/// the literal is what pins *which* three messages.
#[test]
fn loop_re_asks_until_a_round_asks_for_no_tool_calls_R5() {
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
            vec![ev(ProviderEvent::Text("at last".into()))],
            assistant(vec![text("at last")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let (echo, seen) = EchoTool::new("echo");
    let store = SharedStore::new();
    let view = store.view();
    // One entry per request: `store.messages(session)` as it read inside that request's `complete`.
    let at_request: Arc<std::sync::Mutex<Vec<Vec<Message>>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let witness = at_request.clone();
    let observed = view.clone();
    probe.set_on_request(move |index| {
        // Read first, then record under one lock, so the record's position is the request's own
        // number: a provider that asked twice before this fired would show up as a mismatch here
        // rather than as a silently mis-paired witness.
        let read = observed.messages(SESSION);
        let mut recorded = witness.lock().expect("witness");
        assert_eq!(
            recorded.len(),
            index,
            "R5: witness fired out of order with the provider's own request numbering"
        );
        recorded.push(read);
    });
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![echo]);
    let items = drain(agent.prompt(SESSION, "loop for me"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R5: turn did not answer: {items:?}"
    );
    let requests = probe.requests();
    assert_eq!(
        requests.len(),
        2,
        "R5: ask once, then answer, is two provider calls"
    );
    assert_eq!(
        seen.lock().expect("seen").len(),
        1,
        "R5: the call was dispatched"
    );
    let witness = at_request.lock().expect("witness").clone();
    assert_eq!(
        witness.len(),
        2,
        "R5: the witness must have read the store once per request"
    );
    // The strong claim, witnessed at the moment it is made: each request carries exactly what
    // `store.messages(session)` held when that request went out — nothing added, nothing dropped,
    // and no private view of the transcript.
    for (index, request) in requests.iter().enumerate() {
        assert_eq!(
            request.messages,
            witness[index],
            "R5: request {} is exactly store.messages(session) at that moment",
            index + 1
        );
    }
    assert_eq!(
        requests[1].messages,
        vec![
            user("loop for me"),
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse)
            ),
            tool_result("c1", "ok({})"),
        ],
        "R5: prompt, first round's message, its results — nothing added, nothing dropped"
    );
    // And the store has grown since that witness, which is why the request-time read above is the
    // only one that can decide R5: the turn's answering message is in the transcript now and was not
    // in the request. R2 owns that transcript's content; the length is here for two things — to show
    // the witness was not a post-drain read in disguise, and to cross-check that the handle the hook
    // read and the store `Agent` holds are the same store (read here through core's own lock).
    assert_eq!(
        transcript(&agent, SESSION).len(),
        4,
        "R5: the finished transcript holds the answer the second request could not have carried"
    );
    assert_eq!(
        view.messages(SESSION),
        transcript(&agent, SESSION),
        "R5: fixture wiring — the handle the request-time witness read is the agent's own store"
    );
}

/// R5: the stop condition is structural. A round reporting `ToolUse` with no call blocks is the
/// answering round, so it takes one provider call and the transcript ends at `Answer`.
#[test]
fn round_reporting_tool_use_with_no_call_blocks_answers_R5() {
    let provider = ScriptedProvider::new(vec![Round::answered(
        vec![ev(ProviderEvent::Text("no calls here".into()))],
        assistant(vec![text("no calls here")], Some(StopReason::ToolUse)),
    )]);
    let probe = provider.probe();
    let (echo, seen) = EchoTool::new("echo");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );
    let items = drain(agent.prompt(SESSION, "stop reason is not the gate"));

    assert_eq!(
        probe.started(),
        1,
        "R5: only ContentBlock::ToolCall keeps the loop going"
    );
    assert!(
        seen.lock().expect("seen").is_empty(),
        "R5: nothing to dispatch in a round with no call blocks"
    );
    assert_stream(
        "R5",
        &items,
        &[
            Event::Text("no calls here".into()),
            Event::Answer {
                text: "no calls here".into(),
                stop: StopReason::ToolUse,
            },
        ],
    );
}

/// R5, other direction: `EndTurn` alongside a call block continues the loop — two provider calls.
#[test]
fn round_reporting_end_turn_with_a_call_continues_the_loop_R5() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::ToolCall(raw_call(
                "c1",
                "echo",
                json!({}),
            )))],
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::EndTurn),
            ),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("done".into()))],
            assistant(vec![text("done")], Some(StopReason::EndTurn)),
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
    let items = drain(agent.prompt(SESSION, "call plus EndTurn"));

    assert_eq!(
        probe.started(),
        2,
        "R5: a round with a call block re-asks whatever stop it reported"
    );
    assert_eq!(seen.lock().expect("seen").len(), 1);
    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R5: turn did not answer: {items:?}"
    );
}

/// R5, the store's side of "at that moment": a second request carries what the **store** holds when
/// the call goes out, not what the loop remembered when the turn began.
///
/// The distinction needs a message that never passed through the loop. `ExternalStore` keeps its state
/// behind an `Arc` the test also holds (the same reason `SharedStore` does — `Agent::new` takes `S` by
/// value), and its handle can *write*, so a `Role::User` message can land in the agent's own session
/// between the turn's first `Event::ToolResult` and its second `Provider::complete`. The pull hand-off
/// is what makes that window deterministic rather than racy: core parks at a non-terminal emission
/// until the consumer has taken the item (R19/R21), so a consumer that takes the first result is
/// standing between that result's persistence and the next request — which is exactly where R5 says the
/// transcript must be read.
///
/// The read-only `_R5` witness above cannot see this. Nothing the loop appends is distinguishable from
/// what the loop *plans* to append; only an outside write tells a per-request read apart from a copy
/// carried since the turn's first poll.
#[test]
fn second_request_carries_what_the_store_holds_not_what_the_loop_remembered_R5() {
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
            vec![ev(ProviderEvent::Text("answered".into()))],
            assistant(vec![text("answered")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let (echo, seen) = EchoTool::new("echo");
    let store = ExternalStore::new();
    let outside = store.handle();

    // Request-time store reads, one per request, taken inside `Provider::complete` — the same lens the
    // read-only witness uses, now on a store the test also writes.
    let at_request: Arc<std::sync::Mutex<Vec<Vec<Message>>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let witness = at_request.clone();
    let observed = outside.clone();
    probe.set_on_request(move |index| {
        let read = observed
            .read(SESSION)
            .expect("R5: ExternalStore never fails a read");
        let mut recorded = witness.lock().expect("witness");
        assert_eq!(
            recorded.len(),
            index,
            "R5: witness fired out of order with the provider's own request numbering"
        );
        recorded.push(read);
    });

    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![echo]);
    let (items, after_result) = block_on(async {
        let mut stream = agent.prompt(SESSION, "loop with an outside writer");
        let mut items = Vec::new();
        let mut written = None;
        while let Some(item) = stream.next().await {
            let is_result = matches!(item, Ok(Event::ToolResult { .. }));
            items.push(item);
            if is_result && written.is_none() {
                // The turn is parked here, past its first result's append and before its second
                // request. Append through the agent's own store, from the consumer's side.
                outside
                    .append(SESSION, &user("written from outside the loop"))
                    .expect("R5: the agent's store accepts a write from its other handle");
                written = Some(
                    outside
                        .read(SESSION)
                        .expect("R5: read back what was just appended"),
                );
            }
        }
        (items, written)
    });

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R5: the turn must still answer: {items:?}"
    );
    assert_eq!(
        seen.lock().expect("seen").len(),
        1,
        "R5: the round's call was dispatched once"
    );
    let requests = probe.requests();
    assert_eq!(
        requests.len(),
        2,
        "R5: ask once, then answer, is two provider calls"
    );

    // The transcript as the store really held it between the two requests: the loop's own three
    // messages, then the outside write, in the order they were appended.
    let expected = vec![
        user("loop with an outside writer"),
        assistant(
            vec![call("c1", "echo", json!({}))],
            Some(StopReason::ToolUse),
        ),
        tool_result("c1", "ok({})"),
        user("written from outside the loop"),
    ];
    let after_result = after_result.expect("R5: the stream yielded a ToolResult to write after");
    assert_eq!(
        after_result, expected,
        "R5: the outside append landed in the agent's store, in append order"
    );

    let witness = at_request.lock().expect("witness").clone();
    assert_eq!(witness.len(), 2, "R5: one store read per request");
    assert_eq!(
        witness[1], expected,
        "R5: `store.messages(session)` read inside the second `complete` holds the outside message"
    );

    // The requirement itself: request 2 *is* that read. A request assembled from a transcript the loop
    // seeded on its first poll is one message short here, and every post-drain read in the suite stays
    // green while it is wrong.
    assert_eq!(
        requests[1].messages, witness[1],
        "R5: request 2 is exactly store.messages(session) at that moment, outside write included"
    );
    assert_eq!(
        requests[1].messages, expected,
        "R5: prompt, the round, its result, and the message the store gained in between — in that order"
    );
    // Request 1 as a control: it must equal its own read too, and that one is just the prompt.
    assert_eq!(
        requests[0].messages,
        vec![user("loop with an outside writer")],
        "R5: the first request is the prompt alone"
    );

    // And R2's transcript survives the outside write unchanged: core neither drops it nor replays it.
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("loop with an outside writer"),
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse),
            ),
            tool_result("c1", "ok({})"),
            user("written from outside the loop"),
            assistant(vec![text("answered")], Some(StopReason::EndTurn)),
        ],
        "R5/R2: the finished transcript keeps the outside message exactly once, and the answer last"
    );
}

/// R9: the turn stops at the provider-call limit, reporting the budget it took on its first poll,
/// after exactly that many requests — and the round that exhausted the budget still dispatched.
#[test]
fn turn_stops_at_the_provider_call_limit_R9() {
    const LIMIT: u32 = 2;
    let provider = ScriptedProvider::always_asks("echo");
    let probe = provider.probe();
    let (echo, seen) = EchoTool::new("echo");
    let agent = build_agent(provider, MemoryStore::default(), LIMIT, vec![echo]);
    let items = drain(agent.prompt(SESSION, "never stops on its own"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::LimitReached { calls: LIMIT }),
        "R9: expected LimitReached {{ calls: {LIMIT} }}, got {error:?}"
    );
    assert!(
        std::error::Error::source(&error).is_none(),
        "R9: LimitReached wraps nothing"
    );
    assert_eq!(
        probe.started(),
        LIMIT as usize,
        "R9: exactly n requests reach the provider, and the n+1-th is never attempted"
    );
    assert_eq!(
        seen.lock().expect("seen").len(),
        LIMIT as usize,
        "R9: the limit is checked before complete, not before dispatch, so the exhausting round ran"
    );
    let stored = transcript(&agent, SESSION);
    assert_eq!(
        stored.len(),
        1 + 2 * LIMIT as usize,
        "R9: prompt plus {LIMIT} rounds"
    );
    assert_eq!(
        stored[0],
        user("never stops on its own"),
        "R9: the user prompt is appended before the first budget check, so a LimitReached turn still records it (R2)"
    );
    assert!(
        matches!(stored[1].role, Role::Assistant),
        "R9: the round's message is recorded before its dispatch"
    );
    assert!(
        stored[2].role == Role::Tool && stored[4].role == Role::Tool,
        "R9: both rounds' results are recorded: {stored:?}"
    );
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::Answer { .. }))),
        "R9: a turn ended by the limit yields no Answer: {items:?}"
    );
}

/// R9: `max_calls = 1` is not "no calls" — a provider that answers on its first response succeeds.
#[test]
fn max_calls_one_lets_a_single_answering_call_through_R9() {
    let provider = ScriptedProvider::answers("one and done");
    let probe = provider.probe();
    let agent = build_agent(provider, MemoryStore::default(), 1, vec![]);
    let items = drain(agent.prompt(SESSION, "answer at once"));

    assert_stream(
        "R9",
        &items,
        &[
            Event::Text("one and done".into()),
            Event::Answer {
                text: "one and done".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
    assert_eq!(probe.started(), 1);
}

/// R9: `max_calls = 0` sends nothing to the provider, ends with `LimitReached { calls: 0 }`, and
/// still records the user prompt.
#[test]
fn zero_budget_reaches_no_provider_and_still_records_the_prompt_R9() {
    let provider = ScriptedProvider::answers("must not be asked");
    let probe = provider.probe();
    let agent = build_agent(provider, MemoryStore::default(), 0, vec![]);
    let items = drain(agent.prompt(SESSION, "budget of none"));

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::LimitReached { calls: 0 }),
        "R9: expected LimitReached {{ calls: 0 }}, got {error:?}"
    );
    assert_eq!(
        probe.started(),
        0,
        "R9: no request reaches the provider under a zero budget"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![user("budget of none")],
        "R9: the prompt is recorded before the first budget check"
    );
}

/// R24: the config snapshot is taken on the turn's first poll, so a reload that lands mid-turn —
/// after that poll, before the stream ends — reaches only the *next* turn. Asserted with an
/// `Err(Other)` so the turn's item stream is pinned too, and the `Err` reports the old budget.
///
/// The gate is what makes this a witness rather than a tautology: the first poll parks before the
/// provider's first item, so an implementation that snapshotted when that item arrived would take
/// the new limit and fail here.
#[test]
fn mid_turn_config_reload_reaches_only_the_next_turn_R24() {
    // The spec's own numbers: a turn whose first poll happened under `max_calls = 8` still ends after
    // 8 provider calls when `set_config(Config::new(1))` lands after that poll.
    const OLD: u32 = 8;
    const NEW: u32 = 1;
    // Every round the gated provider is asked for streams the same call, so only the budget can end
    // the turn. `Completed` is in the gate's items because dispatch keys on that report.
    let gate = Gate::new(vec![
        ev(ProviderEvent::ToolCall(raw_call("c1", "echo", json!({})))),
        ev(ProviderEvent::Completed {
            message: assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse),
            ),
        }),
    ]);
    let provider = GatedProvider::new(gate.clone());
    let probe = provider.probe();
    let (echo, seen) = EchoTool::new("echo");
    let agent = build_agent(provider, MemoryStore::default(), OLD, vec![echo]);

    let first = block_on(async {
        let mut stream = agent.prompt(SESSION, "snapshot on first poll");
        // The turn's first poll: parked, so this is a snapshot taken with the old budget in place.
        let parked = poll_once(&mut stream);
        assert!(
            parked.is_pending(),
            "R24: the gated provider's first poll must park, or there is no mid-turn window: {parked:?}"
        );
        // The reload lands here: after the first poll, before the stream's first item.
        agent.set_config(Config::new(NEW));
        gate.release();
        let mut items = Vec::new();
        while let Some(item) = stream.next().await {
            items.push(item);
        }
        items
    });

    let error = only_error(&first);
    assert!(
        matches!(error, CoreError::LimitReached { calls: OLD }),
        "R24: a turn keeps the budget its first poll saw, got {error:?}"
    );
    assert!(
        std::error::Error::source(&error).is_none(),
        "R24: the turn ended on its own budget, not on a carried error"
    );
    assert_eq!(
        probe.started(),
        OLD as usize,
        "R24: the old budget is the one that stopped the turn"
    );
    assert_eq!(
        seen.lock().expect("seen").len(),
        OLD as usize,
        "R24: every round under the old budget dispatched"
    );
    // One announcement and one result per round, under the old budget.
    let mut expected: Vec<Event> = Vec::new();
    for _ in 0..OLD {
        expected.push(Event::ToolCall(raw_call("c1", "echo", json!({}))));
        expected.push(Event::ToolResult {
            id: "c1".into(),
            content: "ok({})".into(),
        });
    }
    assert_stream("R24", &first, &expected);

    // Only a later `prompt` sees the new value. The gate stays released, so the second turn runs.
    let second = drain(agent.prompt(SESSION, "next turn"));
    let error = only_error(&second);
    assert!(
        matches!(error, CoreError::LimitReached { calls: NEW }),
        "R24: the next turn takes the reloaded budget, got {error:?}"
    );
    assert_eq!(probe.started(), OLD as usize + NEW as usize);
}

/// R24, the other side of the boundary: a reload that lands between the `prompt` call and the first
/// poll *is* seen, because `prompt`'s body does not run until it is polled. R9's rule then reports
/// that turn's own snapshot, the new value.
#[test]
fn reload_before_the_first_poll_is_seen_by_that_turn_R24() {
    let provider = ScriptedProvider::always_asks("echo");
    let probe = provider.probe();
    let (echo, _) = EchoTool::new("echo");
    let agent = build_agent(provider, MemoryStore::default(), 8, vec![echo]);

    let stream = agent.prompt(SESSION, "reload me before polling");
    agent.set_config(Config::new(1));
    let items = drain(stream);

    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::LimitReached { calls: 1 }),
        "R24: the snapshot is taken on the first poll, so this turn runs under the new budget, got {error:?}"
    );
    assert_eq!(probe.started(), 1);
}
