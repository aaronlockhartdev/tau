# Spec review: issue 3, tau core

Verdict: **pass** on `1aa32c7` (23 requirements, all `Verify: test`).

Two rounds. The first failed on four blockers; the second confirmed each closed and left two
clarifications, both now applied.

## Blockers and how they closed

- **A failing round contradicted the transcript rules.** R20 said a failed round records nothing,
  R2 said appends never roll back, R9 said the round that exhausts the budget records its tool
  results — all three hold only if the unit is the round. So: a round's assistant message is
  appended when that round's provider stream ends without error, and dispatch follows. A failed
  round records nothing; completed rounds are never unwound. R9's recorded round is the *cleanly
  completed* one, checked against the budget on the next iteration.
- **R15 asserted `prompt` returns `CoreError::Storage`** after `prompt` had become a stream. Now the
  stream yields one `Err`, and which messages survive each of the three appends is stated rather
  than left to inference.
- **R23 asked for "tau-core calls no `spawn`"**, which only grepping the crate could check. Now a
  rationale, with the two observable properties as the requirement: the provider is polled on the
  calling thread's `ThreadId` for the whole turn, and the returned stream is `Send + 'static`,
  checked at compile time by a helper generic over `S: Stream + Send + 'static`.
- **R19's "every emitted text appears"** was false for a stream dropped early. Scoped to a stream
  drained to its end; R21 owns the abandoned case.

A hole the review did not raise, closed while fixing B1: emitting `Event::ToolCall` when the
provider yields it let a round that failed midway leave a consumer holding a call whose result
could not arrive. `ToolCall` is now emitted at dispatch. The one exception is a storage failure on
that result's append, which R15 and R19 name instead of hiding.

## Clarifications from the passing round

- R7 fixed only what the provider receives for a name with no registered tool; R19 now adds that
  the consumer sees `ToolCall` then `ToolResult` carrying `no such tool: <name>`.
- R15's "a round's assistant append" did not obviously cover the answering append; now it says a
  failed answering append ends the stream on `Storage` and emits no `Event::Answer`.

## Evidence

Every behavioural claim above was executed in a scratch crate mirroring the surface block before it
reached the spec — 16 passing tests. Notable results behind wording: a round yielding a tool call
then failing produces no `ToolCall` event and stores only the prompt; a storage failure on a
tool-result append leaves `["call", "storage"]` with User and Assistant stored; `max_calls = 0`
still records the prompt, so the prompt append precedes the first budget check; reading `messages`
on seeing `Event::Answer` already finds the assistant message.

`prompt` returns `BoxStream` rather than `impl Stream` because the latter is `!Unpin`, which forced
every consumer into a `Box::pin` before `select_all` could take it.

## Left for later stages

- The surface block is compile-checked as a definition, not as an implementation.
- R21 covers three behaviours (never polled, abandoned mid-turn, provider stopped) in one
  requirement. Splitting it into three tests is the test author's call.
- `futures` for the harness needs `default-features = false, features = ["std", "executor",
  "async-await"]`; bare `default-features = false` has neither `futures::executor` nor
  `select_all`.
