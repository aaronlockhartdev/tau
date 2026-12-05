//! R23: provider-reported blocks are stored and replayed untouched.
use super::util::*;

/// R23: a round whose `Completed` carries reasoning blocks is appended with them exactly as reported
/// — same `text`, same `signature`, same `redacted`, same order — and the next `prompt` on that
/// session sends them back byte-identical. These are the bytes Anthropic 400s on when altered and
/// that Responses needs for stateless multi-turn continuity; core cannot recompute them, so it must
/// not touch them.
#[test]
fn reasoning_blocks_survive_a_round_and_a_replay_R23() {
    let reported = vec![
        reasoning(
            "first thought",
            Some("YnV0IGhlIGRpZCBub3Qgc2F5IGFueXRoaW5n"),
            false,
        ),
        reasoning("", Some("c2lnLXR3by1iaXQtaWRlbnRpY2Fs"), true),
        text("the visible answer"),
    ];
    let provider = ScriptedProvider::new(vec![
        Round::answered(
            vec![
                ev(ProviderEvent::Thinking("first thought".into())),
                ev(ProviderEvent::Text("the visible answer".into())),
            ],
            assistant(reported.clone(), Some(StopReason::EndTurn)),
        ),
        Round::answered(
            vec![ev(ProviderEvent::Text("second".into()))],
            assistant(vec![text("second")], Some(StopReason::EndTurn)),
        ),
    ]);
    let probe = provider.probe();
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);

    drain_ok("R23", agent.prompt(SESSION, "think hard"));
    drain_ok("R23", agent.prompt(SESSION, "and again"));

    let stored = transcript(&agent, SESSION);
    assert_eq!(
        stored[1].content, reported,
        "R23: the round is recorded exactly as the provider reported it, in order"
    );
    let requests = probe.requests();
    assert_eq!(requests.len(), 2, "R23: one request per turn");
    assert_eq!(
        requests[1].messages,
        vec![
            user("think hard"),
            assistant(reported.clone(), Some(StopReason::EndTurn)),
            user("and again"),
        ],
        "R23: the replay sends the stored blocks unchanged"
    );
    // Byte-for-byte, not "same shape": the assertion below compares the whole blocks, and
    // `signature` is compared as bytes so a re-encoding (a padding change, a trim) cannot slip past
    // a structural comparison.
    let replayed = &requests[1].messages[1];
    assert_eq!(
        &replayed.content, &reported,
        "R23: replayed blocks equal the reported ones"
    );
    for (index, block) in replayed.content.iter().enumerate() {
        if let ContentBlock::Reasoning {
            text,
            signature,
            redacted,
        } = block
        {
            let reported_text = match &reported[index] {
                ContentBlock::Reasoning {
                    text,
                    signature,
                    redacted,
                } => (text, signature, *redacted),
                other => panic!("R23: reported block {index} is not reasoning: {other:?}"),
            };
            let (want_text, want_signature, want_redacted) = reported_text;
            assert_eq!(
                text.as_bytes(),
                want_text.as_bytes(),
                "R23: reasoning text changed, block {index}"
            );
            assert_eq!(
                signature.as_ref().map(String::as_bytes),
                want_signature.as_ref().map(String::as_bytes),
                "R23: the opaque payload must come back bit-identical, block {index}"
            );
            assert_eq!(
                *redacted, want_redacted,
                "R23: redacted flag changed, block {index}"
            );
        }
    }
}

/// R23: core never invents a reasoning block. A round reported without one records none, and
/// forwarding `Event::Thinking` to the consumer does not create a stored block — only what `Completed`
/// carried is recorded (R2).
#[test]
fn forwarded_thinking_never_becomes_a_stored_reasoning_block_R23() {
    let provider = ScriptedProvider::new(vec![Round::answered(
        vec![
            ev(ProviderEvent::Thinking("a thought nobody reported".into())),
            ev(ProviderEvent::Text("answer".into())),
        ],
        assistant(vec![text("answer")], Some(StopReason::EndTurn)),
    )]);
    let agent = build_agent(provider, MemoryStore::default(), DEFAULT_MAX_CALLS, vec![]);
    let items = drain(agent.prompt(SESSION, "think out loud"));

    assert!(
        items
            .iter()
            .any(|item| matches!(item, Ok(Event::Thinking(_)))),
        "R23: the thinking delta is still forwarded to the consumer: {}",
        show_all(&events_of(&items))
    );
    let stored = transcript(&agent, SESSION);
    let recorded = &stored[1];
    assert_eq!(
        recorded.content,
        vec![text("answer")],
        "R23: nothing that was not reported in Completed is recorded"
    );
    assert!(
        !stored
            .iter()
            .flat_map(|message| message.content.iter())
            .any(|block| matches!(block, ContentBlock::Reasoning { .. })),
        "R23: core synthesised a reasoning block: {stored:?}"
    );
}
