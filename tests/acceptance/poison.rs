//! R25: a poisoned lock does not end a turn.
//!
//! Poison each public lock the way that *actually* poisons it, which differs per lock: panic while
//! holding `Agent::config`'s **write** guard, and `Agent::store`'s `Mutex` guard. A panicking *read*
//! guard does not poison an `RwLock`, so a recipe that poisoned `config` through `read()` would find
//! an unpoisoned lock, pass against an implementation that `unwrap()`s, and prove nothing.
//!
//! Recovery is asserted through what a later turn yields — never by reading a guard.
use crate::util::*;

/// Panic while holding `agent.config`'s write guard, and confirm the join reports the panic: that
/// `Err` is the evidence the lock really is poisoned, because a lock a panicking *reader* left alone
/// would join `Ok`.
fn poison_config(agent: &Arc<Agent<ScriptedProvider, MemoryStore>>, tag: &str) {
    let poisoned = {
        let agent = agent.clone();
        let tag = tag.to_string();
        std::thread::spawn(move || {
            let _guard = agent.config.write().expect("write guard for poisoning");
            panic!("R25: panicking while holding the config write guard ({tag})");
        })
        .join()
    };
    assert!(
        poisoned.is_err(),
        "R25: the poisoning thread returned Ok, so nothing panicked and config is not poisoned"
    );
    // A writer's poison does fail a later read; that is the state the turn must survive. Asserted
    // here so a fixture that silently left the lock clean cannot pass the turn below.
    assert!(
        agent.config.read().is_err(),
        "R25: config read still succeeds, so the write-guard panic did not poison it"
    );
}

/// The same for the store's `Mutex` guard.
fn poison_store(agent: &Arc<Agent<ScriptedProvider, MemoryStore>>, tag: &str) {
    let poisoned = {
        let agent = agent.clone();
        let tag = tag.to_string();
        std::thread::spawn(move || {
            let _guard = agent.store.lock().expect("store guard for poisoning");
            panic!("R25: panicking while holding the store guard ({tag})");
        })
        .join()
    };
    assert!(
        poisoned.is_err(),
        "R25: the poisoning thread returned Ok, so nothing panicked and the store is not poisoned"
    );
    assert!(
        agent.store.lock().is_err(),
        "R25: the store lock still hands out a guard, so it was not poisoned"
    );
}

/// An answering provider that repeats its one round, so the pre-poison turn and the post-poison turn
/// have the same script and therefore the same expected outcome.
fn scripted_answer(answer: &str) -> ScriptedProvider {
    let mut provider = ScriptedProvider::new(vec![Round::answered(
        vec![ev(ProviderEvent::Text(answer.to_string()))],
        assistant(vec![text(answer)], Some(StopReason::EndTurn)),
    )]);
    provider.repeat_last_forever = true;
    provider
}

fn expected(answer: &str) -> Vec<Event> {
    vec![
        Event::Text(answer.to_string()),
        Event::Answer {
            text: answer.to_string(),
            stop: StopReason::EndTurn,
        },
    ]
}

/// R25: poisoning `Agent::config` by panicking while holding its write guard leaves a later `prompt`
/// yielding what it would have yielded otherwise — the turn's items, then `Answer`. An implementation
/// that `unwrap()`s the poisoned read panics instead, which is the failure this asserts.
#[test]
fn a_poisoned_config_lock_does_not_end_a_turn_R25() {
    let provider = scripted_answer("unbothered");
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);

    // What the same agent yields before the poison, on a different session: the lock guards nothing
    // the poison changes, so this is the post-poison expectation.
    let before = drain_ok("R25", agent.prompt("session-before", "before"));
    assert_eq!(before, expected("unbothered"), "R25: pre-poison baseline");

    poison_config(&agent, "config");

    let after = drain_ok("R25", agent.prompt("session-after", "after"));
    assert_eq!(
        after, before,
        "R25: a turn after a poisoned config RwLock must yield the same items it would have"
    );
    assert!(
        matches!(after.last(), Some(Event::Answer { .. })),
        "R25: the turn ends with Answer, not a panic and not a third terminal outcome: {after:?}"
    );
    assert_eq!(
        transcript(&agent, "session-after"),
        vec![
            user("after"),
            assistant(vec![text("unbothered")], Some(StopReason::EndTurn)),
        ],
        "R25: the recovered turn records what it would have recorded"
    );
}

/// R25: the same for `Agent::store`'s `Mutex`, poisoned by panicking while holding its guard — and
/// the recovery is proven against a *non-empty* store, so a turn that merely survived by failing to
/// write would show up as a missing message.
#[test]
fn a_poisoned_store_lock_does_not_end_a_turn_R25() {
    let provider = scripted_answer("still recording");
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);

    let before = drain_ok("R25", agent.prompt("session-before", "before"));
    poison_store(&agent, "store");

    let after = drain_ok("R25", agent.prompt("session-after", "after"));
    assert_eq!(
        after, before,
        "R25: a turn after a poisoned store Mutex must yield the same items it would have"
    );
    assert!(
        matches!(after.last(), Some(Event::Answer { .. })),
        "R25: the turn ends with Answer, not a panic and not a third terminal outcome: {after:?}"
    );
    assert_eq!(
        transcript(&agent, "session-before"),
        vec![
            user("before"),
            assistant(vec![text("still recording")], Some(StopReason::EndTurn)),
        ],
        "R25: the poison left the stored transcript intact"
    );
    assert_eq!(
        transcript(&agent, "session-after"),
        vec![
            user("after"),
            assistant(vec![text("still recording")], Some(StopReason::EndTurn)),
        ],
        "R25: the recovered turn writes through the same poisoned lock"
    );
}

/// R25: both locks poisoned at once, with a tool round in the turn that follows, so recovery is
/// proven across every store operation a turn performs — the start-of-turn read, the prompt append,
/// the round's append, each result's append — and not just the first one.
#[test]
fn a_turn_survives_both_locks_poisoned_R25() {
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
            vec![ev(ProviderEvent::Text("recovered".into()))],
            assistant(vec![text("recovered")], Some(StopReason::EndTurn)),
        ),
    ]);
    let (echo, seen) = EchoTool::new("echo");
    let agent = build_agent(
        provider,
        MemoryStore::default(),
        DEFAULT_MAX_CALLS,
        vec![echo],
    );

    poison_config(&agent, "both-config");
    poison_store(&agent, "both-store");

    let items = drain(agent.prompt(SESSION, "poisoned world"));
    assert_stream(
        "R25",
        &items,
        &[
            Event::ToolCall(raw_call("c1", "echo", json!({}))),
            Event::ToolResult {
                id: "c1".into(),
                content: "ok({})".into(),
            },
            Event::Text("recovered".into()),
            Event::Answer {
                text: "recovered".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
    assert_eq!(
        seen.lock().expect("seen").len(),
        1,
        "R25: the round dispatched"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![
            user("poisoned world"),
            assistant(
                vec![call("c1", "echo", json!({}))],
                Some(StopReason::ToolUse)
            ),
            tool_result("c1", "ok({})"),
            assistant(vec![text("recovered")], Some(StopReason::EndTurn)),
        ],
        "R25: every append the turn makes gets through the poisoned lock"
    );
}
