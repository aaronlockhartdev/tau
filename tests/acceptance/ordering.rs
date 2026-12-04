//! The instant a message becomes visible to a consumer: `Answer` follows its own append (R1).
//!
//! R1's last clause is a claim about an *instant* — "when `Answer` arrives, `messages` for the
//! session already holds that assistant message" — and an instant cannot be witnessed by a read
//! taken after the drain: every ordering of `append` and the emission ends in the same final
//! transcript. So both tests here read the store at one of the two moments that do differ between
//! the two orderings.
//!
//! Which moments those are is set by the hand-off in `crates/tau-core/src/stream.rs`: a non-terminal
//! `Tx::emit` parks the turn until the consumer has taken the item, so an emission through it leaves
//! the loop suspended mid-yield and the store readable from the consumer's side; the terminal
//! `Tx::finish` does not park, so the turn's last step runs to completion inside the very poll that
//! hands `Answer` over, and no observer can stand between a terminal push and what follows it. The
//! first test reads the store at the yield; the second makes the append itself fail, which is the
//! only way the second ordering can be caught even when the emission is terminal.
use crate::util::*;

/// R1: a consumer that reads the store on the `Answer` item, in the poll cycle that handed the item
/// over, already finds the answering message there — core appends first, so it cannot race the loop.
///
/// The read goes through `StoreView`, a handle onto the very store the agent owns, rather than
/// `transcript(&agent, ..)`: reading through the agent needs core's own store lock, and a loop that
/// held that guard across its yield would make this read block instead of fail. The view observes
/// the transcript, not core's locking, so it answers the requirement and nothing else.
#[test]
fn answer_follows_its_append_R1() {
    let store = SharedStore::new();
    let view = store.view();
    let provider = ScriptedProvider::answers("already written");
    let probe = provider.probe();
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![]);

    let (items, stored_at_answer) = block_on(async {
        let mut stream = agent.prompt(SESSION, "write before you answer");
        let mut items = Vec::new();
        let mut stored_at_answer = None;
        while let Some(item) = stream.next().await {
            if matches!(item, Ok(Event::Answer { .. })) {
                // The witness: this runs between the item going out and the loop's next step.
                stored_at_answer = Some(view.messages(SESSION));
            }
            items.push(item);
        }
        (items, stored_at_answer)
    });

    let at_answer = stored_at_answer.expect("R1: the turn produced an Event::Answer to read on");
    assert_eq!(
        at_answer,
        vec![
            user("write before you answer"),
            assistant(vec![text("already written")], Some(StopReason::EndTurn)),
        ],
        "R1: the answer's own message is in the store at the moment Answer is handed over"
    );
    assert_eq!(
        view.messages(SESSION),
        at_answer,
        "R1: nothing further is appended after the answer's emission"
    );
    assert_eq!(
        probe.started(),
        1,
        "R1: answering asked the provider exactly once"
    );
    assert_stream(
        "R1",
        &items,
        &[
            Event::Text("already written".into()),
            Event::Answer {
                text: "already written".into(),
                stop: StopReason::EndTurn,
            },
        ],
    );
}

/// R1, the same ordering seen from the side the consumer cannot skip: when the answering message
/// cannot be written, no `Answer` reaches the consumer at all.
///
/// This is the witness for the ordering when the emission is the terminal one, which parks nobody:
/// an implementation that emits `Answer` and appends after it hands an unwritable answer to the
/// consumer and then reports the failure, so the stream carries an answer the store does not hold.
/// R1's ordering is what forbids that, and it is asserted here on a one-round turn — the shortest
/// shape in which the answering append is the whole rest of the turn.
#[test]
fn an_unwritable_answer_is_never_emitted_R1() {
    // Appends in order: 0 the prompt, 1 the answering assistant message — the one that fails.
    let store = FailingStore::new().fail_append([1]);
    let provider = ScriptedProvider::answers("cannot be stored");
    let probe = provider.probe();
    let agent = build_agent(provider, store, DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "an answer with nowhere to go"));

    assert!(
        !items
            .iter()
            .any(|item| matches!(item, Ok(Event::Answer { .. }))),
        "R1: an answer that was never appended must not reach the consumer: {items:?}"
    );
    let error = only_error(&items);
    assert!(
        matches!(error, CoreError::Storage(_)),
        "R1: the refused append surfaces as CoreError::Storage, got {error:?}"
    );
    assert_eq!(
        source_text(&error).as_deref(),
        Some("append 1 refused by test"),
        "R1: source() carries the store's own error text"
    );
    assert_eq!(
        probe.started(),
        1,
        "R1: the turn ended at the failed write, with no further round"
    );
    assert_eq!(
        transcript(&agent, SESSION),
        vec![user("an answer with nowhere to go")],
        "R1: the prompt stays and the unwritable answer is absent from the store too"
    );
}
