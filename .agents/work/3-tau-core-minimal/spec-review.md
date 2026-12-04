# Spec review — issue #3

Artifact: `spec.md` at `ecdea8e` (branch `issue-3`). 25 requirements, all `Verify: test` — R16 moved
out of `manual` at round five, so no requirement carries a recorded manual verdict.

## Verdict

**Fail** at every round so far, the last of them reading `91e7e22`; the paragraphs below narrate the
rounds in order, so this one describes the round that read `20794ad`.
to the `Config` passed to `Agent::new` while R24 made the turn's first-poll snapshot authoritative, so
the `_R24` pre-poll test had no determined expected value. Also five wording defects and three nits, each
verified against the file before being applied, and two of them — the dependency count and a mangled
sentence — authored by this artifact's own whole-line edits. All eight are fixed; the round that read
`e8b6ab8` still passes on everything it covered. Re-run at `70b6329` (`alias/brains`): another fail,
six blockers, all about *witnesses* rather than design — tests that
would pass against a wrong implementation. R24's prescribed program could not distinguish a first-poll
snapshot from a first-item one; R22 checked the provider's thread only, so a dispatcher running tools on
a worker passed; R19's orphan clause named one orphan where a round of A/B/C leaves C orphaned too; R15
and R20 competed over the terminal error when persisting R20's partial fails; poisoned-lock recovery
carried a caller-visible promise with no id; and R16 was marked `manual` for a claim a compile fixture
decides. All six closed, plus two wording defects — one of them mine, contradicting my own previous
commit about `ToolCall` additivity. R25 was added for the recovery promise, making 25 ids all
`Verify: test`. What the earlier rounds settled and this one did not
reopen: the requirements are assertable from the document alone, and the two shapes a test author most
easily gets wrong — when a round's message is recorded, and when a turn's config snapshot is taken —
each have one definition and one program.

Round six read `91e7e22` (`alias/brains`, a fresh agent rather than a resumed one, since a reviewer
re-reading its own list grades that list instead of the document). Verdict fail, four blockers, and the
class shifted again: not witnesses this time but *pairs of requirements naming different outcomes for
one sequence* — R3 and R7 both mandating text for a truncated round naming an unknown tool; R17's
"first request holds the prompt and nothing else" colliding with R5's replay once R9 has let a session
fill; R16's fixtures being unable to see a constructor they do not name; and R19's tail orphans needing
a store guarantee — `append` returning `Err` must leave the session unchanged — that the trait never
made, so core, having no rollback, could not keep transcript and event stream in agreement. The R25
recipe repeated round five's defect and I caught it by measurement rather than argument: a panicking
read guard does not poison an `RwLock`, so the prescribed program would pass against an `unwrap()`
implementation. Write-guard poisoning and the `Mutex` case are both measured here, as are the two
negative diagnostics (E0061 arity, E0599 missing `Default`), which the previous text collapsed into one
code it had only half-remembered.

Two errors were in the prompt I sent that reviewer, recorded so this round's findings are weighted
accordingly: I described the consumer harness as having no trait implementations when it implements
`Provider` and `Tool`, and I restated a lockfile-count claim this artifact had already retracted above.
Neither invalidates a finding — none rests on either — but a future round should be handed the tree's
state rather than my recollection of it. The reviewer's own loop judgement was to stop independent
prose review after these corrections and write acceptance tests, on the grounds that R1–R25 are
contiguous, each carries one `Verify` line, and the two programs it was asked to check (R24's
first-poll gate, R22's per-poll thread witness) are writable against the declared surface.

Reviewing happened in passes by agents that did not write the spec, and the author checked every
finding against the file before applying it. Two artifacts exist (`2b8cc07`, then its rewrite
`e97954c`) and they record the same review of the streaming revision, not two reviews. Findings
closed elsewhere are named here by the commit that closed them, because the conversation is not
evidence and the pass numbering in commit messages ("round-2", "third-pass") does not agree with
itself.

## What streaming cost

Streaming was added late, on the human's request, after earlier rounds had passed a non-streaming
design. It reached the requirements (R19–R24) and the public surface, and it invalidated those
rounds: `prompt` returns a stream instead of a `String`, so every "returns" phrasing and every
assertion written against a return value had to become an assertion about stream items.

That was the cheap moment. Doing it after acceptance tests exist rewrites every test helper in the
suite.

## The record, as far as it goes

One review predates the two artifacts: it ran against the non-streaming spec and failed, and its
findings went into `457aba9`. Two of them were defects in the file rather than disagreements —
`CoreError` carried no `Display`/`Error` impl for the trait objects R10 returns, and
`#[derive(Default)]` on a `u32` budget yields 0, which as a default means "call no provider";
`DEFAULT_MAX_CALLS` and the impls closed both. It is also the pass whose blocker was the invented
`max_wall_time`.

`2b8cc07` and its fuller rewrite `e97954c` record one review of the streaming revision in two
rounds: the first failed on four blockers (below), the second confirmed each closed and added one
more, which is the `e97954c` item about R5's stop test firing on a `Length` round — a `Length` round
answers every call by rejecting it, so the loop would stop where R3 says re-ask. The stop test is now
that a round asks for no calls at all. That artifact reviewed `e8b6ab8`.

Six commits sit between `e8b6ab8` and the artifact's own head, and they came out of further review
passes on the `Config` seam and the reload boundary. Those passes are known only from their commit
messages ("close round-2 findings", "close third-pass findings"), which number themselves
inconsistently, so no count is offered here. What they settled is in the spec and is listed under
Blockers below.

The `Config` seam itself — `max_calls` moving out of `Agent` into `Config` behind an `RwLock`, with
no `Default`, added in `a82c566` — was a design change the human asked for, not a review finding, and
it is what R16 and R24 now pin.

## Blockers raised after streaming, and what closed them

**R20 contradicted R2, R3 and R9.** R20 said a failed round records nothing while R2 said the prompt
and every completed round stay, and the dispatch rule keyed on the stream ending "cleanly", which
had come to mean both "reported `Completed`" and "returned `Ok`". A round ending without `Completed`
therefore both dispatched and did not. Closed by naming one gate: `Completed` ends a round, dispatch
keys on that same report. "Cleanly" is gone from the file.

**R15 asserted a return value the stream signature does not produce.** `prompt` returns a stream, so
"yields `Err`" had to say where the error surfaces, and the failed-append path needed a readable
transcript instead of a pointer to R11, which describes a session never appended to.

**"Core calls no spawn" is not observable** (raised against the id then numbered R23, now R22). No
acceptance test can see the absence of a spawn. Moved to rationale; the requirement now pins the two
properties that follow from it and can be asserted: the provider's `complete` and every poll of its
stream run on the calling thread, and the returned stream is `Send + 'static`.

**R19's universals collided with R21 and R20.** R19 claimed every dispatched call gets both events
and that only a `Storage` failure orphans a `ToolCall`; a dropped stream emits nothing. R19 is scoped
to a stream drained to its end, and `ToolCall` is emitted at dispatch time, so the ordering follows
from the single gate rather than a list of exceptions.

**A reload's effect on a running turn admitted two readings with opposite expected call counts**
(now R24). "Mid-turn" had no definition, so the same sentence allowed a test to set `max_calls`
before or after the snapshot and expect 8 or 1. Fixed in `3bb6e83`: mid-turn is defined once, as
after the turn's first poll and before its stream ends, with the program that exercises it — one
`stream.next()`, then `set_config`, then drain — and `set_config`'s doc comment says the same thing
instead of the vaguer "from the NEXT prompt".

## One finding that was not in the spec

Pass 1 reported a blocker against "R6 promises `max_wall_time`, default 300s". No such requirement
existed; the text came from the author's own review brief. The reviewer was right to report that it
could not find it. Kept here because the failure mode is one a reviewer cannot guard against: a brief
that asserts things about the artifact invites the reviewer to audit them.

## Claims removed for not being reproducible

Two dependency claims that had been written as measurements were deleted rather than defended.

- `futures` with `default-features = false, features = ["std", "executor"]`: the lockfile counts
  originally claimed are not reproducible — the delta turns out to depend on which dev-dependencies
  the baseline already carries. What stands is what was compiled: that pair builds `block_on`,
  `StreamExt::next`, `stream::select_all` and `future::join_all`, and the `join!`/`select!` macros
  are what `async-await` adds. The last part matters, because an `_R3` author writing a concurrent
  tool fake reaches for `join!` and gets `E0433`.
- "Streaming adds 7 lockfile entries over the 13-entry baseline" is replaced by the tree measured on
  this toolchain: `tau-core` with its six dependencies resolves to 22 lockfile entries, and carries
  two major `syn` versions, `2.0.119` through `async-stream-impl` and `3.0.10` through
  `thiserror-impl`. A single-dependency crate resolves to one entry, so any "adds N" figure is
  meaningless without naming the baseline; the tree is stated instead.

Two other over-claims were narrowed on the way: R11's empty-read rule is a contract on
`SessionStore` that this test asserts through the only implementation in scope, `MemoryStore`, and
R2 states its empty-transcript paths as examples rather than an exhaustive list.

## A line the spec carries that this branch disproved

The waiver under Public surface says requirement "ids never renumber". That is true prospectively —
tests match on the id, so after the acceptance suite exists an id is fixed forever — but this branch
renumbered once: pass 3 withdrew an R22 (fan-in, written as though core shipped it), and dropping
that heading in `6cc93fc` pulled R23–R25 down a place. It was free only because no test referenced
an id yet. The line now says so where it is written.

## A finding fixed differently than prescribed

R20's `ContentBlock::Text(t)` was reported as E0423 against a named-field variant, and the prescribed
fix was to spell the literal `Text { text: t, signature: None }`. The field was deleted instead. No
requirement tests a signed text block — R23's parenthetical was its only mention — and the two
round-trip payloads that must survive untouched, Anthropic `thinking.signature` and Responses
`encrypted_content`, both describe reasoning, so they live on `Reasoning`. Gemini attaches its
`thoughtSignature` to the function-call part, which is `ToolCall`, and `Text` was the one variant with
a field nothing used while the variant that genuinely needs an opaque slot had none. So the named-field
shape on `Text` encoded a guess about a provider's wire format, which is adapter work. `Text(String)`
makes R20's original literal correct as written, and `ToolCall` gained `#[non_exhaustive]` so a real
payload there is additive when `tau-providers` exists.

## Verification performed

- 24 headings, each with exactly one `Verify:` line; ids contiguous R1–R24, no gaps, no withdrawn
  heading. Every `R<n>` reference resolves to a heading whose subject matches.
- `mise run lint:md` clean.
The public-surface block extracted from the markdown and compiled, with one substitution: the bodyless
`pub fn prompt` in its inherent `impl` gets `{ unimplemented!() }`, which rustc otherwise rejects as
"associated function in `impl` without body". Stating it matters — an earlier version of this artifact
claimed the block compiled verbatim and did not, so the gate certified nothing until the substitution
was named. Re-verified at this head: extraction plus that one substitution is `cargo check` clean
(warnings only), and this is the gate the skeleton is built against. This caught what lint cannot: a
replacement once left prose inside the `rust` block, and rumdl does not read fences. Extraction and
`cargo check` are part of this stage from that point on.

That gate compiled the library alone, which was not enough: at `df3feb2` it passed while the surface
carried `#[non_exhaustive] pub struct ToolCall` with no constructor — legal in-crate, `E0639` for the
harness, which is a separate crate — and while `MemoryStore` never implemented `SessionStore`, so
`Agent::new(..., MemoryStore::default(), ...)` failed to compile for every test that builds an agent.
Neither is visible from inside the crate. The gate is now two-stage: the surface block as a library,
then a second crate that depends on it as a dev-dependency and does what a `_R3`/`_R19` test must —
implement `Provider` and `Tool`, build a `ToolCall` and a four-field `Message`, call `Agent::new` with
`MemoryStore`, and drive the stream with `StreamExt::next`. That consumer build is what caught both.
Both stages ran in a scratch crate under `/tmp`, not in this tree; nothing in the repository has been
compiled against this surface yet, and the harness body's own assertions are type-checked but not run,
so they evidence constructibility rather than a witness having executed. They are labelled as such in
`spec.md` rather than presented as repo verification.

- Behaviour that was in question was prototyped in a scratch crate on this toolchain rather than
  argued: drop-cancellation, `Send + 'static`, thread identity across a turn, `max_calls == 0`
  recording the prompt, the two `PoisonError::into_inner` recoveries, and the `futures` feature set
  above.
- Fan-in was prototyped and then deliberately left out of the requirements. `prompt` returning a
  `BoxStream` is what makes a consumer able to merge turns; merging several turns is not a
  requirement of this issue.

## Failure modes seen writing this

Both worth naming because they recurred.

**Whole-line edits written from a fragment.** `replace` overwrites the whole line, so a replacement
written as the tail of a sentence silently deleted the row's leading `| tool dispatch |` and orphaned
`proof:` mid-paragraph. Caught twice by reading the diff line by line, and repaired from `git show
HEAD` both times. Any markdown table row must be written whole.

**A repair that reintroduces the defect, and a review summary that outruns its own record.** The
R24 fix above stated its consequence in a way that, under first-poll semantics, set the *new* limit
for a test that wanted the old one; a fix to a wording-level contradiction needs the same adversarial
read as the sentence it replaced. The same holds for this artifact: an earlier draft of it numbered
review passes it had never witnessed and placed round-1 fixes in round 4. Every claim about process
here is keyed to a commit or to the previous artifact because the conversation is not evidence.
