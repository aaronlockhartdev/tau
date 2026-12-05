//! The turn's stream machinery, written against `core::task` and nothing else.
//!
//! `futures-util` is not a dependency: its `stream!` and `join_all` would decide the shape of the
//! crate for the convenience of one function each, and the spec's cost claim is that core carries no
//! runtime. What replaces them:
//!
//! * [`channel`] — the hand-off between a turn and whoever reads it. A turn yields at each event and
//!   takes no further step until the consumer has taken that event, so the consumer's poll *is* the
//!   back-pressure: nothing queues up ahead of it, and a stalled consumer stalls the provider
//!   connection behind the loop rather than a queue inside core.
//! * [`turn_stream`] — a [`Stream`] over an `async` turn body. The body is not even constructed until
//!   the stream's first poll (R21) and is dropped where it stands when the stream is dropped (R21).
//!   No task, no thread, no executor: the body is polled inside `poll_next`, on whichever thread got
//!   there (R22).
//! * [`dispatch_all`] — poll every call of a round on every pass, so they run together (R3, R26).
//! * [`ProviderStream`] — read one provider stream, and stop *at* its `Completed` (R19).

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};

use futures_core::Stream;

use crate::model::{BoxError, ProviderEvent};
use crate::{BoxStream, CoreError, Event};

/// The sending half. Cloned freely: every handle points at the same queue.
#[derive(Clone)]
pub(crate) struct Tx {
    shared: Arc<Mutex<Queue>>,
}

/// The receiving half, held by the stream.
pub(crate) struct Rx {
    shared: Arc<Mutex<Queue>>,
}

#[derive(Default)]
struct Queue {
    items: VecDeque<Result<Event, CoreError>>,
    /// A terminal item is in the queue: the turn is over, and nothing else belongs in the stream (R19).
    done: bool,
}

/// The hand-off a turn emits through.
pub(crate) fn channel() -> (Tx, Rx) {
    let shared = Arc::new(Mutex::new(Queue::default()));
    (
        Tx {
            shared: Arc::clone(&shared),
        },
        Rx { shared },
    )
}

impl Tx {
    /// Hand one event to the consumer and stop there, until the consumer has taken it.
    pub(crate) async fn emit(&self, event: Event) {
        self.push(Ok(event), false).await;
    }

    /// End the turn — `Answer`, or the one `Err` — with nothing after it (R19).
    pub(crate) async fn finish(&self, terminal: Result<Event, CoreError>) {
        self.push(terminal, true).await;
    }

    /// Queue `event`, then park until the consumer has taken it.
    ///
    /// [`TurnStream`] drains the queue on every poll in which it polls the body, and polls the body
    /// on every poll where it has nothing queued to hand over, so the item pushed here is always
    /// taken before the next park: at most one event sits in the queue, which is the whole
    /// back-pressure story. A terminal item does not park — the body is ending anyway, and the
    /// stream reads the queue before it looks at the body again.
    async fn push(&self, event: Result<Event, CoreError>, terminal: bool) {
        let mut slot = Some(event);
        let mut yielded = false;
        std::future::poll_fn(|_cx| {
            let mut queue = self.lock();
            if queue.done && !terminal {
                // Past the end of the turn. The loop never emits here, and the stream would never
                // read it either way (R19).
                slot = None;
                return Poll::Ready(());
            }
            if yielded {
                // The consumer took it; the turn may take its next step.
                return Poll::Ready(());
            }
            if let Some(event) = slot.take() {
                queue.items.push_back(event);
                if terminal {
                    queue.done = true;
                    return Poll::Ready(());
                }
                yielded = true;
            }
            Poll::Pending
        })
        .await;
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Rx {
    /// Move everything queued into `into`. Returns `true` once the turn has ended.
    fn drain(&self, into: &mut VecDeque<Result<Event, CoreError>>) -> bool {
        let mut queue = self
            .shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        into.append(&mut queue.items);
        queue.done
    }
}

/// A turn body, boxed so the stream can own it without naming its type.
pub(crate) type Body = Pin<Box<dyn Future<Output = ()> + Send + 'static>>;

/// A [`Stream`] over a turn body: hand over what it queued, end when it ended.
pub(crate) struct TurnStream {
    /// The body's builder, not run yet. Taken on the stream's first poll, which is what makes a turn
    /// nobody polled record nothing at all — not even the user prompt (R21).
    start: Option<Box<dyn FnOnce() -> Body + Send + 'static>>,
    body: Option<Body>,
    rx: Rx,
    /// Events taken out of the queue that have not been handed over yet.
    ready: VecDeque<Result<Event, CoreError>>,
    done: bool,
}

/// Build the stream `prompt` hands back. `build` runs exactly once, on the stream's first poll.
pub(crate) fn turn_stream<F>(build: F) -> BoxStream<'static, Result<Event, CoreError>>
where
    F: FnOnce(Tx) -> Body + Send + 'static,
{
    let (tx, rx) = channel();
    Box::pin(TurnStream {
        start: Some(Box::new(move || build(tx))),
        body: None,
        rx,
        ready: VecDeque::new(),
        done: false,
    })
}

impl Stream for TurnStream {
    type Item = Result<Event, CoreError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let me = self.get_mut();
        // An event already out of the queue goes out first, and the body is not polled to make room
        // for it: the consumer sets the pace (R21).
        if let Some(item) = me.ready.pop_front() {
            return Poll::Ready(Some(item));
        }
        if me.done {
            return Poll::Ready(None);
        }
        if let Some(start) = me.start.take() {
            me.body = Some(start());
        }
        if let Some(body) = me.body.as_mut()
            && Future::poll(body.as_mut(), cx).is_ready()
        {
            me.body = None;
        }
        // Drain after polling: this is the moment a parked `emit` is waiting for.
        if me.rx.drain(&mut me.ready) {
            me.done = true;
        }
        if let Some(item) = me.ready.pop_front() {
            return Poll::Ready(Some(item));
        }
        if me.done || me.body.is_none() {
            // The body is over and the queue is empty. The loop always ends by `finish`ing, so a
            // stream that gets here ended on `Answer` or on its one `Err`, never on silence (R19).
            return Poll::Ready(None);
        }
        Poll::Pending
    }
}

/// One tool call's future. Owned outright — including the `Arc<dyn Tool>` it runs and the `args` it
/// was handed — so one registration can carry two calls (R26).
pub(crate) type Job = Pin<Box<dyn Future<Output = Result<String, BoxError>> + Send + 'static>>;

/// Poll every job to completion, all of them on every pass, and return the results **in job order**.
///
/// This is what lets the loop answer R3: a `for call in calls { … call.await }` runs one tool at a
/// time, and a witness that records `start` on its first poll and `end` on its last then reads
/// `start, end, start, end` — the interleaving the requirement rejects. Pairing each job with its own
/// result slot, then handing the slots back in order, is separately what keeps the answers in the
/// model's call order whatever order the tools finished in. Neither step spawns, so all of it runs on
/// the polling thread (R22).
pub(crate) async fn dispatch_all(mut jobs: Vec<Job>) -> Vec<Result<String, BoxError>> {
    // One slot per job, and the two vectors are the same length by construction: the slots are sized
    // from `jobs` and `jobs` is never grown afterwards, so the zip below binds every job to a slot.
    let mut results: Vec<Option<Result<String, BoxError>>> =
        (0..jobs.len()).map(|_| None).collect();
    // shortcut: every wake rescans every slot, so a round pays rescans = jobs x passes. Measured,
    // release: 2_048 jobs that each pended 16 to 31 times cost 65_536 rescans, and the same 2_048 with
    // one job parking 1000 times costs 2_050_048 — 31x, because a skewed round is what "finish at
    // different times" actually describes. Wall-clock is not the exposure (that skewed round is 0.7 ms,
    // and 100_000 jobs in one round is 5 ms); the count is bounded by nothing in core, so a provider
    // reporting that many calls in a round gets that many allocations plus the scan. Track finished jobs
    // separately if a provider ever does.
    std::future::poll_fn(|cx| {
        let mut pending = 0usize;
        for (job, slot) in jobs.iter_mut().zip(results.iter_mut()) {
            if slot.is_some() {
                continue;
            }
            match Future::poll(job.as_mut(), cx) {
                Poll::Ready(value) => *slot = Some(value),
                Poll::Pending => pending += 1,
            }
        }
        if pending > 0 {
            return Poll::Pending;
        }
        Poll::Ready(
            results
                .iter_mut()
                .map(|slot| slot.take().expect("every job reports once"))
                .collect(),
        )
    })
    .await
}

/// A provider's stream, pinned, as the loop reads it.
pub(crate) struct ProviderStream {
    inner: Pin<Box<dyn Stream<Item = Result<ProviderEvent, BoxError>> + Send + 'static>>,
}

impl ProviderStream {
    pub(crate) fn new(
        stream: impl Stream<Item = Result<ProviderEvent, BoxError>> + Send + 'static,
    ) -> Self {
        ProviderStream {
            inner: Box::pin(stream),
        }
    }

    /// The next event. `None` when the stream ended, which the loop treats as a round that never
    /// completed (R20). The loop stops calling this the moment it sees `Completed`, so no item past
    /// that report is ever polled (R19).
    pub(crate) async fn next(&mut self) -> Option<Result<ProviderEvent, BoxError>> {
        let mut inner = self.inner.as_mut();
        std::future::poll_fn(move |cx| inner.as_mut().poll_next(cx)).await
    }
}
