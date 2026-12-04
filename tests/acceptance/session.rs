//! The session store on its own: an unseen id, and isolation between ids (R11, R12).
//!
//! Both are asserted through `MemoryStore`, the only implementation in scope. A later backend
//! inherits the obligation without inheriting these tests.
use crate::util::*;

/// R11: reading a session id that was never appended to returns an empty list and is not an error.
/// The first prompt on a session is always an id the store has not seen, so an error there would
/// make first use impossible.
#[test]
fn unknown_session_has_no_messages_R11() {
    let store = MemoryStore::default();

    let messages = store
        .messages("never-used")
        .expect("R11: an unseen id is an empty transcript, not an error");
    assert!(messages.is_empty(), "R11: unseen id returned {messages:?}");

    // And the same id, still unseen, is read by the loop without incident: the contract is what the
    // turn relies on, not just what a direct call returns.
    let provider = ScriptedProvider::answers("first contact");
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt("brand-new", "hello there"));

    assert!(
        matches!(items.last(), Some(Ok(Event::Answer { .. }))),
        "R11: the first prompt on an unseen session must succeed, got {items:?}"
    );
    assert_eq!(
        transcript(&agent, "brand-new"),
        vec![
            user("hello there"),
            assistant(vec![text("first contact")], Some(StopReason::EndTurn)),
        ],
        "R11: a session exists once a message is appended to it — there is no create to call"
    );
}

/// R11: there is no `create`. A session comes into being at its first append, which is what makes a
/// create call worthless at this layer.
#[test]
fn a_session_exists_at_its_first_append_R11() {
    let mut store = MemoryStore::default();
    assert!(
        store.messages("s").expect("R11").is_empty(),
        "R11: unseen reads empty"
    );

    store
        .append("s", &user("the first word"))
        .expect("R11: append to an unseen id");
    assert_eq!(
        store.messages("s").expect("R11"),
        vec![user("the first word")],
        "R11: the append is what created the session"
    );
    assert!(
        store.messages("t").expect("R11").is_empty(),
        "R11: appending to one id did not create another"
    );
}

/// R12: sessions in one store are isolated — each `messages` holds only its own, in its own order.
#[test]
fn sessions_in_one_store_are_isolated_R12() {
    let mut store = MemoryStore::default();
    store.append("b", &user("bee one")).expect("seed b");
    store.append("a", &user("ay one")).expect("seed a");
    store
        .append(
            "b",
            &assistant(vec![text("bee two")], Some(StopReason::EndTurn)),
        )
        .expect("seed b");

    assert_eq!(
        store.messages("a").expect("R12: read a"),
        vec![user("ay one")],
        "R12: session a holds only its own messages"
    );
    assert_eq!(
        store.messages("b").expect("R12: read b"),
        vec![
            user("bee one"),
            assistant(vec![text("bee two")], Some(StopReason::EndTurn)),
        ],
        "R12: session b holds its own, in its own order"
    );
}

/// R12: the same isolation through the loop — two turns on two sessions neither share a transcript
/// nor see each other's history.
#[test]
fn two_sessions_driven_by_one_agent_stay_isolated_R12() {
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![ev(ProviderEvent::Text("for a".into()))],
            assistant(vec![text("for a")], Some(StopReason::EndTurn)),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("for b".into()))],
            assistant(vec![text("for b")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);

    drain_ok("R12", agent.prompt("a", "prompt a"));
    drain_ok("R12", agent.prompt("b", "prompt b"));

    assert_eq!(
        transcript(&agent, "a"),
        vec![
            user("prompt a"),
            assistant(vec![text("for a")], Some(StopReason::EndTurn)),
        ],
        "R12: session a is untouched by session b's turn"
    );
    assert_eq!(
        transcript(&agent, "b"),
        vec![
            user("prompt b"),
            assistant(vec![text("for b")], Some(StopReason::EndTurn)),
        ],
        "R12: session b is untouched by session a's turn"
    );
    let requests = probe.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1].messages,
        vec![user("prompt b")],
        "R12: b's turn replays b's transcript only"
    );
}
