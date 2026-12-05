//! The turn loop: rounds, dispatch, persistence, and the budget (R2, R3, R5, R9, R19..R26).
//!
//! One invariant runs through this file: **a store lock is never held across an `await`**. Every store
//! operation goes through [`with_store`], an ordinary (non-`async`) function, so the `MutexGuard` dies
//! before the caller reaches its next `.await` — which is what keeps the turn's future `Send` (R22)
//! and what stops a slow store from sitting on the agent across a provider round trip.

use std::sync::Arc;

use crate::Agent;
use crate::model::{
    CompletionRequest, ContentBlock, Message, ProviderEvent, Role, StopReason, ToolCall,
};
use crate::store::SessionStore;
use crate::stream::{Job, ProviderStream, Tx, dispatch_all};
use crate::traits::Provider;
use crate::{CoreError, Event, NO_COMPLETED, TRUNCATED_ANSWER};

/// Run one turn to its terminal item.
///
/// Nothing here has run until the returned future is first polled, because the future is built only
/// when the stream behind it is (R21) — and dropping that stream drops this future where it stands:
/// the provider stream it holds goes with it, and what had not been appended is never appended (R21).
pub(crate) async fn run<P: Provider + 'static, S: SessionStore + Send + 'static>(
    agent: Arc<Agent<P, S>>,
    session: String,
    text: String,
    out: Tx,
) {
    // The budget snapshot, taken on the turn's first poll (R24): a `set_config` landing after this
    // point reaches the next turn, not this one.
    let max_calls = agent
        .config
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .max_calls;

    // R17: this is the only message the loop authors for the user, and nothing here writes
    // `Role::System` or `Role::Developer` — standing instructions belong to a later issue.
    let prompt = crate::user_message(&text);
    // Two operations, one lock, in the order the requirements pin: read, then append. The read is
    // here for its ordering and not for its value — a turn whose start-of-turn read fails records
    // nothing at all, not even the prompt (R2, R15), and that is only true while the read comes
    // first. It is *not* the transcript the turn runs on: each request re-reads the store at the
    // moment of the call (R5), so nothing the loop remembers can drift from what the store holds.
    if let Err(error) = with_store(&agent, |store| {
        // R11: an unseen session reads empty, which is what makes a first turn possible.
        store.messages(&session).map_err(CoreError::Storage)?;
        // The prompt is appended before the first budget check — which is why a turn ended by
        // `LimitReached` still records it (R9) — and it is the first thing in the request (R5).
        store
            .append(&session, &prompt)
            .map_err(CoreError::Storage)?;
        Ok(())
    }) {
        return out.finish(Err(error)).await;
    };

    // The budget counts every call to `Provider::complete`, including the answering one, and is
    // checked before the call — never before dispatch — so the round that exhausts it still runs
    // (R9).
    let mut used = 0u32;
    loop {
        if used >= max_calls {
            return out
                .finish(Err(CoreError::LimitReached { calls: used }))
                .await;
        }
        used += 1;

        // A request is a snapshot of the *store*, read here at the moment the call goes out: exactly
        // `store.messages(session)`, so a message another consumer appended between rounds is in the
        // next request and nothing the loop appended is missing (R5). Carrying a copy of the
        // transcript forward from the turn's first read cannot satisfy that — it holds only what this
        // loop appended, which is indistinguishable from what it plans to append. The cost is one store
        // read per round on top of the turn's start-of-turn read — `messages()` runs N+1 times for an
        // N-round turn — which is the price of "at that moment": R5's equality is a claim
        // about the store, and only a read of the store can honour it. A read that fails is a store
        // failure like any other (R15): the turn ends at it, with nothing half-sent.
        let messages = match with_store(&agent, |store| {
            store.messages(&session).map_err(CoreError::Storage)
        }) {
            Ok(messages) => messages,
            Err(error) => return out.finish(Err(error)).await,
        };
        // Plus every registered tool's spec in registration order (R6, R13).
        let request = CompletionRequest {
            messages,
            tools: agent.tools.iter().map(|tool| tool.spec()).collect(),
        };
        let stream = match agent.provider.complete(&request).await {
            Ok(stream) => ProviderStream::new(stream),
            // The round never began, so there is nothing to record (R10).
            Err(error) => return out.finish(Err(CoreError::Provider(error))).await,
        };

        let round = stream_round(stream, &out).await;
        let message = match round {
            Round::Completed(message) => message,
            Round::Failed { partial, failure } => {
                // R20: keep what arrived, as one message, and let the store own the outcome if
                // writing *that* fails too.
                if let Err(error) = append(&agent, &session, &partial) {
                    return out.finish(Err(error)).await;
                }
                return out.finish(Err(failure)).await;
            }
        };

        // Round-granular persistence (R2): the reported message is stored before its tools run, and
        // `Answer` comes only after its own append (R1).
        if let Err(error) = append(&agent, &session, &message) {
            return out.finish(Err(error)).await;
        }

        let wanted = call_blocks(&message);
        if wanted.is_empty() {
            // The stop condition is structural, not the reported reason: only the absence of
            // `ToolCall` blocks ends the loop (R5). The `EndTurn` substitution belongs to the event;
            // the stored message keeps what the provider reported (R19, R2).
            return out
                .finish(Ok(Event::Answer {
                    text: answer_text(&message),
                    stop: message.stop.clone().unwrap_or(StopReason::EndTurn),
                }))
                .await;
        }

        // Announce every call before any result, with the arguments the round reported, whole (R19).
        for call in &wanted {
            out.emit(Event::ToolCall(call.clone())).await;
        }

        let contents = dispatch_round(&agent, &wanted, is_truncated(&message)).await;
        for (call, content) in wanted.iter().zip(contents) {
            // One result per call — success, tool failure, and unknown name alike (R3, R7, R8).
            let result = Message {
                role: Role::Tool,
                content: vec![ContentBlock::Text(content.clone())],
                tool_call_id: Some(call.id.clone()),
                stop: None,
            };
            // Appended first, and only then emitted, so transcript and stream agree about what a tool
            // answered (R4, R15, R19). A refused append ends the turn here: the calls announced after
            // it keep their announcement with no result, which is the only orphan shape a turn can
            // have (R19).
            if let Err(error) = append(&agent, &session, &result) {
                return out.finish(Err(error)).await;
            }
            out.emit(Event::ToolResult {
                id: call.id.clone(),
                content,
            })
            .await;
        }
    }
}

/// What one provider round produced.
enum Round {
    Completed(Message),
    /// The assistant message to record, and the error to report once it is recorded (R20).
    Failed {
        partial: Message,
        failure: CoreError,
    },
}

/// Forward a round's deltas as they arrive, and hand back the round's report.
///
/// A `ProviderEvent::ToolCall` is neither forwarded nor dispatched: dispatch waits for the `Completed`
/// that makes the round real, so a round that announced a call and then failed runs nothing and shows
/// no `Event::ToolCall` for it (R19, R20). Reading stops *at* `Completed`, so nothing past it is read
/// (R19).
async fn stream_round(mut stream: ProviderStream, out: &Tx) -> Round {
    // `None` and `Some("")` are different states and R20 records them differently: nothing arrived,
    // versus a text delta that arrived and carried no characters. A plain `String` collapses them.
    let mut arrived: Option<String> = None;
    loop {
        match stream.next().await {
            Some(Ok(ProviderEvent::Text(text))) => {
                arrived.get_or_insert_with(String::new).push_str(&text);
                out.emit(Event::Text(text)).await;
            }
            // Forwarded as received, and never stored: only what `Completed` carried is recorded (R23).
            Some(Ok(ProviderEvent::Thinking(text))) => out.emit(Event::Thinking(text)).await,
            Some(Ok(ProviderEvent::ToolCall(_))) => {}
            Some(Ok(ProviderEvent::Completed { message })) => return Round::Completed(message),
            Some(Err(error)) => {
                return Round::Failed {
                    partial: partial_message(arrived.as_deref()),
                    failure: CoreError::Provider(error),
                };
            }
            // `Ok(None)` is never a way to end a round (R19), so it cannot produce an `Answer`. It is
            // the same failed round with no provider error behind it, and core authors the text (R20).
            None => {
                return Round::Failed {
                    partial: partial_message(arrived.as_deref()),
                    failure: CoreError::Provider(NO_COMPLETED.into()),
                };
            }
        }
    }
}

/// The one assistant message a failed round keeps: the text that arrived, and nothing else (R20).
/// No `Reasoning` block — a round that never completed reported none — and no `ToolCall` block, whose
/// result would never come and which every provider would reject on replay.
///
/// `None` is R20's "empty `content` if none arrived"; `Some(text)` is its `vec![ContentBlock::Text(t)]`
/// for `t` the concatenation of the deltas that arrived, and an empty `t` came from deltas that said
/// nothing, which is still a delta that arrived (`Event::Text` forwarded it unchanged, R19). So
/// `Some("")` records one empty text block and `None` records none.
pub(crate) fn partial_message(arrived: Option<&str>) -> Message {
    Message {
        role: Role::Assistant,
        content: arrived
            .map(|text| vec![ContentBlock::Text(text.to_string())])
            .unwrap_or_default(),
        tool_call_id: None,
        stop: Some(StopReason::Error),
    }
}

/// Run a round's calls together and give back their result texts **in call order** (R3, R26).
///
/// Each job owns its `Arc<dyn Tool>` and its `args`, which is what lets one registration carry two
/// calls of the same tool (R26); a call's answer is read back at the call's own position, so one that
/// finished second is still the second answer the model reads (R3).
async fn dispatch_round<P: Provider, S: SessionStore>(
    agent: &Arc<Agent<P, S>>,
    calls: &[ToolCall],
    truncated: bool,
) -> Vec<String> {
    // `answered` holds the text for a call that needs no tool: a truncated round's, or R7's. A slot
    // left empty is a call that has a job, and it is the next job pushed — so the empty slots, read
    // in call order, line up with `dispatch_all`'s results in job order, and no stored index joins
    // them.
    let mut answered: Vec<Option<String>> = (0..calls.len()).map(|_| None).collect();
    let mut jobs: Vec<Job> = Vec::new();
    // Both sides come from `calls`, so the zip is the same length as `calls` by construction.
    for (slot, call) in answered.iter_mut().zip(calls) {
        if truncated {
            // A truncated round never looks the name up, so this text wins over R7's (R3).
            *slot = Some(TRUNCATED_ANSWER.to_string());
            continue;
        }
        // Exact string equality against `spec().name`, first registration wins (R3).
        if let Some(tool) = agent
            .tools
            .iter()
            .find(|tool| tool.spec().name == call.name)
        {
            let tool = Arc::clone(tool);
            let args = call.args.clone();
            jobs.push(Box::pin(async move { tool.call(&args).await }));
        } else {
            *slot = Some(format!("no such tool: {}", call.name));
        }
    }

    // Consumed in order: `jobs` gained one entry per empty slot, in call order, so the next result is
    // always the current call's.
    let mut ran = dispatch_all(jobs).await.into_iter();
    answered
        .into_iter()
        .map(|slot| match slot {
            Some(text) => text,
            None => match ran.next().expect("a call with no text has a job") {
                // A tool's error text *is* its answer: fed back to the model (R8), not the end of
                // the turn (R14).
                Ok(text) => text.clone(),
                Err(error) => error.to_string(),
            },
        })
        .collect()
}

/// The `ToolCall` blocks a round reported, in the order it reported them (R3).
pub(crate) fn call_blocks(message: &Message) -> Vec<ToolCall> {
    message
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::ToolCall(call) => Some(call.clone()),
            _ => None,
        })
        .collect()
}

pub(crate) fn is_truncated(message: &Message) -> bool {
    matches!(message.stop, Some(StopReason::Length))
}

/// The answer text of a reported message: its `Text` blocks concatenated in order, and nothing else
/// — never the deltas, which arrived separately (R1).
pub(crate) fn answer_text(message: &Message) -> String {
    let mut out = String::new();
    for block in &message.content {
        if let ContentBlock::Text(text) = block {
            out.push_str(text);
        }
    }
    out
}

fn append<P: Provider, S: SessionStore>(
    agent: &Arc<Agent<P, S>>,
    session: &str,
    message: &Message,
) -> Result<(), CoreError> {
    with_store(agent, |store| {
        store.append(session, message).map_err(CoreError::Storage)
    })
}

/// One store operation, guard included.
///
/// Deliberately not `async`: the guard cannot outlive this call, so no `MutexGuard` is alive at any
/// `await` point in the loop and the turn's future stays `Send` (R22). A poisoned lock is recovered
/// from rather than panicked on — poison changes nothing about what the lock guards (R25).
fn with_store<P: Provider, S: SessionStore, T>(
    agent: &Arc<Agent<P, S>>,
    store: impl FnOnce(&mut S) -> Result<T, CoreError>,
) -> Result<T, CoreError> {
    let mut guard = agent
        .store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    store(&mut guard)
}
