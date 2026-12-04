# Spec review — issue #3

Artifact: `spec.md` at `e8b6ab8` (branch `issue-3`).
Reviewed adversarially, twice, by an agent that did not write it.

## Verdict: pass

Round 1 was a fail: four blockers. Round 2 confirmed each closed, and added two
clarifications and one more blocker, all now fixed. Nothing open remains.

## Blockers and what closed them

**B1 — R20 contradicted R2, R3 and R9.** R20 first said a failed round records
nothing, while R2 said the prompt and every completed round stay. Worse, the
dispatch rule was keyed on the stream ending "cleanly", which had come to mean
two different things: a round that reported `Completed` and a stream that
returned `Ok`. A round ending without `Completed` therefore both dispatched and
did not.

Closed by naming one gate. `Completed` ends a round; dispatch keys on that same
report, so a round that fails midway and a stream that stops without one both
dispatch nothing. "Cleanly" is gone from the file. R20 records the partial as
one assistant message with `stop == StopReason::Error` and no tool-call block,
because a replayed call with no matching result is a request every provider
rejects. R9's recorded `tools` stay consistent for the same reason.

**B2 — R15 asserted a return value the stream signature does not produce.** `prompt`
returns a stream, so "yields `Err`" needed to say *where* the error surfaces,
and the failed-append path needed a readable transcript rather than a pointer to
R11's empty-read rule, which describes a session never appended to.

**B3 — R23's "core calls no spawn" is not observable.** An acceptance test
cannot see the absence of a spawn. Moved to rationale; the requirement now pins
the two properties that follow from it and can be asserted: the provider's
`complete` and every poll of its stream run on the calling thread (`ThreadId`
equal for the whole turn), and the returned stream is `Send + 'static`, checked
at compile time by a helper generic over `S: Stream + Send + 'static`.

**B4 — R19's universals collided with R21 and with R20.** R19 claimed every tool
call that reaches dispatch gets both events, and that only a `Storage` failure
orphans a `ToolCall`. A dropped stream emits nothing, and a round without
`Completed` reaches no dispatch at all. R19 is now scoped to a stream drained to
its end, and `ToolCall` is emitted at dispatch time, so the ordering follows
from the single gate rather than from a list of exceptions.

**B5 (round 2) — R5's stop test fired on a Length round.** The loop stopped when
"a round leaves no call unanswered", and a `Length` round answers every call by
rejecting it, so the test said stop where R3 says re-ask. The stop test is now
that a round asks for no calls at all, and R3's Length paragraph says in its own
words why the round continues.

## Should items, resolved

- R2 states appends happen per completed message; the prompt is appended before
  the first budget check, so `max_calls == 0` records the prompt as the only
  message and never calls a provider.
- R1 allows an empty delta concatenation, and `Event::Answer` is emitted after
  its message is appended, so reading the store on seeing `Answer` finds it.
- R18's first request was set equal to the previous transcript *plus* the new
  prompt, inside a clause that excluded the new prompt. Rewritten.
- R21's "only turn that records nothing" was refuted by its own next paragraph
  and by R15; now scoped to abandonment, with the never-polled case named as the
  only abandonment that leaves the transcript empty.
- R6's note argued the opposite of what makes duplicate names observable; two
  tools under one name yield two `ToolSpec` entries, one per registration.
- R22 withdrawn: it read as though core shipped fan-in. `prompt` returning a
  `BoxStream` is what R23 pins; merging N turns is the consumer's job. The note
  that neither `Event` nor `CoreError` carries a session id stands as a comment
  on R23, since `select_all` cannot report which input an item came from.
- Dependency cost measured, not guessed: streaming adds 7 lockfile entries over
  the 13-entry baseline, including a second major `syn`, and `futures` with
  default features costs the same 17 entries as the minimal feature set.

## One defect the review did not raise

A replacement written without its leading doc-comment marker left prose inside the `rust` block, so
the public surface was not valid Rust. Markdown lint passes over code fences, so nothing caught it
until the block was extracted and passed to `cargo check`, which is part of this stage's verification
from here on.

## Verification performed here

- 24 requirement headings, 23 `Verify:` lines; the one heading without one is
  the withdrawn R22, which says so.
- No broken paragraph endings, no duplicated lines, no doubled conjunctions.
- `mise run lint:md` clean.
- The public-surface block extracted and compiled clean.
- Each requirement whose behaviour was in question was prototyped in a scratch
  crate on this toolchain, including drop-cancellation, `Send + 'static`, thread
  identity, fan-in across heterogeneous providers, and `max_calls == 0`.
