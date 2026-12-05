# Pre-PR review: issue #3, `tau-core` minimal

verdict: pass

Reviewed `main...HEAD` (`c9c0463d`..`b895e0f`, 31 files, 10 844 insertions) at HEAD `b895e0f`, clean
tree. All mutants were built in a scratch copy at `/tmp/taumut` (plus `/tmp/taumeta`, `/tmp/tauorphan`,
`/tmp/tau3`, `/tmp/tauspec`); the review tree was never modified — `git status --short` is empty at the
end of this run, and `diff -r` against the pristine copy matches.

## Manual verdicts

**None. There are no `Verify: manual` requirements to judge.** Derived from the spec, not from any
artifact:

- `grep -c "^Verify: test" .agents/work/3-tau-core-minimal/spec.md` → **26**
- `grep -c "Verify: manual" ...` → **0**

So every one of R1–R26 is decided by a test, and the gate is exactly the test verdicts below. Nothing
here needed a human. I still record the two items a human is the only one who can settle, because they
are *judgements* the suite cannot reach, not requirements:

| Item | Verdict |
| --- | --- |
| R16's documented hole — a hypothetical `Agent::with_defaults(provider, store)` would defeat R16's promise with no red test behind it. This is stated in **four** places, and I re-checked the premise directly: `grep -rn "pub fn new\|with_defaults" crates/tau-core/src/lib.rs` yields only `Config::new` (`lib.rs:72`) and `Agent::new` (`lib.rs:96`), so **no budget-free constructor exists** and no `_R16` fixture reaches for one. Human judgement: accept the documented gap, or ask for a fourth fixture. | Not triggered by this diff. |
| The orphaned-`ToolCall` semantics — a human must decide whether a transcript core can produce and cannot repair is an acceptable public contract. See *Orphaned `ToolCall` by abandonment* under "Answers to the specific questions asked"; I reproduced it and judged it defensible-but-underspecified. | Flagged for human sign-off, not a defect I can prove. |

### Re-audit of grep-only claims (prompted by the B1 error)

Because one grep-confirmed finding did not survive contact with the file, I re-ran the rest rather than
restate them. Outcome: **S3 and S4's observable hold exactly; S4's stated mechanism was wrong and is
corrected; a probe of mine that appeared to hang was my own nested-lock bug, not core's.**

- **S3 (dead accessors)** — confirmed independently: `0` call sites for `recorded`, `read_count`,
  `set_on_drop`.
- **S4 (lint:links crawls nothing)** — observable confirmed (`🔍 0 Total`), but I had attributed the
  single occurrence to a fenced code block. It is at `SKILL.md:25`, outside the file's fences (`14/17`,
  `36/42`), and skipped as an **inline code span**. Corrected above.
- **S2 (read arithmetic)** — re-measured cleanly: `reads=4` for a 3-round turn, so "one `messages()`
  call per round" is short by the start-of-turn read. Stands.
- **A probe that hung was mine, not core's.** An earlier run of `probe_read_count_per_round` exceeded a
  900 s timeout and I reported only the working variants. That was incomplete: a hang in a turn loop
  would be a blocker, and I should have chased it instead of routing around it. It reproduces, and the
  cause is the probe, not `tau-core` — it called `transcript(&agent, …)` **while holding**
  `agent.store.lock()` in the same statement, and `transcript` re-locks the same non-reentrant
  `Mutex` (`util.rs:176`). Taking the count, dropping the guard, then calling `transcript` completes:
  `PROBE-FIXED reads=4 transcript=6 terminal_ok=true`, 0.00 s. Worth recording as a harness footgun:
  `Agent::store` is a plain `Mutex` and the harness offers two doors into it, so a test can deadlock
  itself in one line. **No core defect, and nothing blocking.**

## Coverage (derived by grep, both directions)

```text
comm -23 <spec R ids> <acceptance test-name R ids>   → empty
comm -13 <spec R ids> <acceptance test-name R ids>   → empty
```

All 26 ids have at least one test naming them, and no test names an id the spec does not define.
Counts per id: R1 4, R2 2, R3 7, R4 1, R5 4, R6 2, R7 1, R8 1, R9 3, R10 1, R11 2, R12 2, R13 1,
R14 1, R15 6, R16 1, R17 1, R18 1, R19 6, R20 7, R21 2, R22 3, R23 2, R24 2, R25 3, R26 1 = **68**.

Note on the other half of the witness set: **all 44 unit tests in `crates/tau-core/src/tests.rs` carry
no `_R<n>` suffix** (`grep -cE 'fn [a-z0-9_]+_R[0-9]+'` → 0), so the mechanical pass above covers the
acceptance suite only. I did not treat that as a finding — the ids are the acceptance suite's naming
rule (`tests/acceptance/main.rs:8`) — but it means unit coverage cannot be grepped, and I checked those
44 by reading and by mutant instead.

## Gates I ran myself

All re-run against the review tree, and re-run a second time at the end of the session. No gate is
described here without having been executed.

| Gate | Result |
| --- | --- |
| `mise run test` | **112 tests run: 112 passed, 0 skipped** (68 acceptance + 44 unit) |
| `mise run lint:rust` | exit 0 (clippy `--all-targets -D warnings`, workspace) |
| `mise run typecheck` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |
| `mise run lint:md` | `Success: No issues found in 21 files` |
| `mise run lint:links` | exit 0 — but see Finding 6: it crawled **zero** links (`🔍 0 Total`) |
| `cargo test -p tau-core` | **44 passed; 0 failed** (+ 0 doc-tests) |
| `mise run doctor` | `ready`, exit 0 |

**One gate in the spawn prompt is a misnomer and I did not run it as described.** The prompt calls
`cargo test -p tau-core` "the trybuild compile-fail suite for R16". It is neither: it is the 44 unit
tests, and there is no trybuild anywhere in the repo — R16's compile-fail fixtures are
`std::process::Command` running `cargo check` on generated temp-dir crates (`r16_compile.rs:15-49`,
and the spec says "No `trybuild`"). The R16 fixtures do run, under `mise run test`
(`r16_compile::every_agent_names_its_own_provider_call_budget_R16 ... PASS [7.3s]`). The distinction
matters because `cargo test -p tau-core` alone runs **no** R16 coverage.

## Findings

### Blockers

**None.** No blocker stands. My single blocker (B1, "the memory's R16 citation points at a test that
does not exist") was **a misreading on my part** and is retracted below in full rather than downgraded —
it was never a defect in this branch, and leaving it as a Should would misrepresent what I found.

**B1 — RETRACTED. The citation resolves; I read a partial quotation as the whole of it.**

I claimed `grep -n "with_defaults" tests/acceptance/r16_compile.rs` returned no match. It returns a
match, at line 61, which sits inside the 52–63 range I myself cited:

```text
$ grep -n "with_defaults" tests/acceptance/r16_compile.rs
61:/// `Agent::with_defaults(provider, store)` would defeat that promise and leave all three fixtures in
exit=0
```

Reading `r16_compile.rs:58-62` in full — the sentence I truncated — the header says, on its own:

> *The scope is what the fixtures can see: these two names. **They cannot decide the wider promise** that
> core invents no budget-free way to build an agent — **a hypothetical
> `Agent::with_defaults(provider, store)` would defeat that promise and leave all three fixtures in
> their expected state.** R16 says so itself; no test here reaches for it.*

That is the same proposition as the memory's (`tau-core.md:29-31`: *"a hypothetical
`Agent::with_defaults` **defeats** R16's promise … while leaving all three fixtures passing, so a
budget-free constructor is a review question with no red test behind it"*). My error was reading only
the first clause — *"They cannot decide the wider promise"*, which is about the fixtures' reach — and
inferring the header therefore asserted the opposite of a defeat, when the clause immediately after
supplies the defeat explicitly. My supporting greps were also wrong: I reported `grep -rn
"with_defaults" .` as returning "only the memory line"; it returns the test line, the memory line, and
`rationale.md:84`, `acceptance.md:346` (plus my own review).

Two consequences, both favourable to the branch:

- The memory's citation is **accurate to the file, the line range, and the claim**. Nothing to fix.
- The substance is stronger than I credited. It is now corroborated in four places, and I re-checked the
  premise directly: `grep -rn "pub fn new|with_defaults" crates/tau-core/src/lib.rs` yields only
  `Config::new` (`lib.rs:72`) and `Agent::new` (`lib.rs:96`) — **no budget-free constructor exists**, and
  no `_R16` fixture reaches for one. So the documented hole is real, is documented where the memory says
  it is, and is not triggered by this diff.

This is the one place a reviewer's "confirmed by grep" was wrong, so I re-ran every other grep-backed
claim against the actual files; results are folded into S2/S3/S4 below, with the one correction (S4's
mechanism) called out there.

### Should

**S1 — `dispatch_all`'s `shortcut:` note (`crates/tau-core/src/stream.rs:207-210`) states the
arithmetic for the wrong axis, and understates the case it is guarding by ~31×.**
The note says: *"every wake rescans every slot, so a round whose jobs finish at different times does
O(jobs) work per wake; the polls themselves stay linear (measured 50_176 for 2_048 jobs that each pended
16 to 31 times)"*.

Both numbers reproduce exactly — I built the instrumented copy and re-ran it:
`MEASURE uniform-2048 job_polls=50176 outer_passes=32 scans=65536`. The problem is what the number
*means*: that is the **uniform** case, where the claim is optimally true. The quadratic cost lives in
rescans, and that scales as `passes × jobs`, so the same shape costs **65 536 rescans** — and a skewed
round, which is what "jobs finish at different times" actually describes, is far worse:

| shape (2_048 jobs unless noted) | job polls | outer passes | **rescans** | wall |
| --- | --- | --- | --- | --- |
| uniform, 16–31 parks each (the note's case) | 50 176 | 32 | 65 536 | <10 ms |
| one job parks 1000×, rest 1× | 5 095 | 1 001 | **2 050 048** | 8.8 ms |
| fan-out 50 000 jobs (no bound in core) | 149 999 | 4 | 200 000 | 5 ms |

So the parenthetical proves the least alarming point available while the sentence claims the risk is
about jobs finishing at *different* times — precisely the skewed case the number does not measure. I
also ran the fan-out question directly: 50 000 jobs in one round complete in 5 ms, so **unbounded
fan-out is CPU-cheap and is not a performance defect worth blocking**; the real exposure is that
nothing bounds the *count*, so a hostile or buggy provider turns one round into 50 000
`Box::pin` allocations plus a 200 k-iteration scan. Related and not currently bounded either: name
resolution calls `Tool::spec()` per tool per call (`turn.rs:249-252`), measured at **4 108 `spec()`
invocations** for a 2 048-call round over 6 registrations — `spec()` returns an owned `ToolSpec`
(String + String + `Value`), so a `Tool::spec()` that builds fresh on each call allocates 4 k times per
round.

**S2 — the R5 cost claim is off by one, in both `turn.rs:75-76` and `.agents/memories/tau-core.md:67`.**
Both say the per-request store read costs *"one `messages()` call per round"*. There is one read per
round **plus the discarded start-of-turn read**: a 2-round turn performs 3 reads, a 3-round turn 4.
Measured with `FailingStore::read_count()`, which exists in the harness and is never called by any test:
`PROBE-FAIL3 items=6 reads=4` (3 rounds) and `reads=3` (2 rounds). Small, but it is a stated cost in
the file that justifies a design decision, and the number quoted is not the number performed.

**S3 — `.agents/memories/tau-core.md:107-113` ("Open fixture gaps") under-reports two gaps in the same
family as the three it lists.** Re-verified after the B1 error, with call-site greps run to completion
(`grep -rn "\.<name>(" tests/acceptance/*.rs`): all three report **zero** call sites, so this one holds:

- `FailingStore::recorded()` (`util.rs:1084`) and `FailingStore::read_count()` (`util.rs:1088`) —
  `0` call sites each. `read_count` is exactly the accessor that would pin S2's read arithmetic, and it
  is dead. `util.rs:16` `#![allow(dead_code)]` is what keeps this invisible to the gate.
- `ProviderProbe::set_on_drop` — `0` call sites (defined twice, on the probe at `util.rs:377` and the
  provider at `:457`; neither is reached). R21's abandonment witness counts
  `probe.dropped()` (`turns.rs:398`) instead of running a hook — the one `Drop` hook the harness
  offers, so a provider that wants to assert its stream is gone when the turn is dropped cannot.
  The listed gap for `set_on_request` is real; this sibling gap is not listed.

**S4 — `mise run lint:links` is a no-op: it crawls the repo and reports `🔍 0 Total`, 0 links checked.**
The observable is real and reproduced (`lychee --offline --config lychee.toml .` → `🔍 0 Total … 🚫 0
Errors`). The config is *not* the problem: `lychee.toml` sets `hidden = true`, `no_ignore = true` and
`include_fragments = "full"`, and its own comment warns that without `hidden` a scan would *"find ZERO
files and report a clean 0 errors"*. The cause is that the repo simply has no crawlable Markdown link:
scanning every tracked file for `[text](target)` syntax finds two occurrences, and neither is a link —

- `.agents/skills/conventions-acceptance/SKILL.md:25` — `` `[R1](spec.md#r1-reject-expired-tokens)` `` ,
  an **inline code span** (backticks). My first write-up attributed this to a fenced block; that was
  wrong, and I checked the fences this time: the file's only fences are `14/17` (``` ```markdown ````)
  and `36/42` (` ```bash `), so line 25 is outside them and is skipped because it is inline code.
- `crates/tau-core/src/traits.rs:9` — `[`Agent::prompt`](crate::Agent::prompt)`, an intra-doc Rust link,
  not Markdown. Lychee does not crawl Rust sources, correctly.

So `lint:links` cannot fail today, in any direction: it has nothing to resolve. That makes the gate's
green meaningless rather than reassuring, and it is **pre-existing** — `.agents/skills/` is untouched by
this branch (`git log main..HEAD -- .agents/skills/` is empty), so it is not this diff's regression and
not a reason to hold the PR.

**S5 — two requirements are pinned by a single witness each; both hold under mutation, but they are
the thinnest points in the set.** I built the mutants rather than inferring:

- **R24's "snapshot on the first poll, not inside `prompt`"**: mutant taking the snapshot inside
  `prompt` and threading it into `run` is killed by exactly **2** tests
  (`tau-core::the_budget_snapshot_is_taken_on_the_first_poll_not_inside_prompt`,
  `reload_before_the_first_poll_is_seen_by_that_turn_R24`). `mid_turn_config_reload_reaches_only_the_next_turn_R24`
  does **not** catch it, because that turn's first poll is the turn's first poll either way. R24 rests
  on those two.
- **R3's first-registration-wins**: mutant `.iter().rev().find(...)` is killed by exactly **1** test
  (`first_registered_match_wins_R3`).
Both are witnessed, so this is not a coverage failure — it is the residual risk if either test is ever
"tidied".

### Nits

**N1 — three harness helpers and `tests/acceptance/util.rs:4-6`'s preamble describe the pre-impl tree.**
"there is no implementation in this tree yet, so the whole target fails to compile" (also
`main.rs:16-18`, and `failures.rs:244` cross-references `failures.rs:123` which is a different
function than the one the sentence means). Not blocking: this branch is the implementation, and these
lines are its own history. They will read as wrong to the next agent that opens the file.

## What I verified by mutation

I built **25 mutants** and ran the full 112-test suite against each, in isolation, with the patch
confirmed present in the binary before running (an earlier batch of mine produced two false "survived"
results from stale builds; every row below is a re-run with the marker confirmed, and where a mutant
"survived" I checked the patch by hand and rebuilt it until it was real).

| Mutant (requirement broken) | Result |
| --- | --- |
| R5 carried-transcript from turn start (the pre-fix implementation) | **killed, 9 tests** — incl. both `_R5` witnesses |
| R5 start-of-turn read **deleted** | killed, 3 |
| R5 prompt appended **before** the start-of-turn read | killed, 3 — both `_R15` read tests + `the_store_is_never_held_across_a_provider_call` |
| R20 `Some("")` → no content | killed, 3 (both empty-delta `_R20` + unit) |
| R20 `None` → one empty block | killed, 2 |
| R20 `NO_COMPLETED` path records `Some("")` | killed, 2 |
| R1 `Answer` emitted before its append (true reversal) | killed — `an_unwritable_answer_is_never_emitted_R1` reports `[Text, Answer, Err]` |
| R2 round appended after its dispatch | killed, 25 |
| R21 work done eagerly inside `prompt` | killed (`never_polled_turn_appends_nothing_R21` + unit) |
| R3 `dispatch_all` made serial | killed, 7 — incl. `_R3` interleaving, `_R3` order, `_R22` thread |
| R3 `Length` round dispatches anyway | killed, 3 |
| R3 last-registered match wins | killed, 1 |
| R3 duplicate call ids deduplicated | killed, 1 |
| R4 event text ≠ stored text | killed, 21 |
| R6 specs sorted instead of registration order | killed, 2 |
| R9 limit also checked before dispatch | killed (`turn_stops_at_the_provider_call_limit_R9`) |
| R9 `LimitReached` reports live config, not snapshot | killed, 1 |
| R10 failed `complete` still appends | killed, 2 |
| R11 unseen session reads as error | killed, **88** |
| R17 synthesises a `Role::System` preamble | killed, 9 |
| R19 results emitted before appended | killed, 4 |
| R19 keep polling past `Completed` | killed, 1 |
| R19 `Answer` emitted twice | killed, 17 |
| R23 signatures stripped on replay | killed, 2 |
| R24 budget re-read every round | killed, 1 |
| R25 store lock `unwrap()` | killed, 3 |
| R25 config read `unwrap()` | killed, 4 |
| R22 tools dispatched on worker threads | killed, 32 |

**Zero mutants survived.** Combined with the empty bidirectional `comm`, I found no requirement whose
mechanism the suite fails to witness.

## Answers to the specific questions asked

**Unbounded buffering — not a problem; the premise does not hold.** There is no
`channel_tx(128, NO_CAPACITY)` in this tree: `grep -rn "channel_tx\|NO_CAPACITY"` returns nothing and no
commit on the branch ever introduced it (`git log -S"NO_CAPACITY"` is empty). `channel()`
(`stream.rs:48-56`) is an **unbounded** `VecDeque` — but `Tx::push` (`:76-102`) parks after every
non-terminal push until the consumer drains it, and `TurnStream::poll_next` (`:156-187`) only polls the
body when its local `ready` queue is empty. Measured with an instrumented `QUEUE_HIGH` counter on a
turn producing 433 events (30 rounds × 40 × 512-char deltas + 8 calls):
`items=433 pushes=433 queue_high_water=1`. With the consumer **abandoned after the first item** and
given 10 000 further polls: `pushes=433 queue_high_water=1` — the turn does not run ahead at all; it
stays parked at the item it handed over. So the bound is **1 event**, structurally, and R21 is the
mechanism that delivers it. The one unbounded thing is a single event's size (a huge delta is held
whole), which is inherent to `Event::Text(String)` and not a buffering defect. No `shortcut:` needed.

**Nothing bounds tool calls within one round — real, cheap, and accurately scoped but wrongly numbered.**
See S1. `dispatch_round` builds one `Box::pin` future per call with no ceiling, so a provider reporting
50 000 calls allocates 50 000 jobs. That completes in 5 ms, so it is not a latency or memory cliff at
any plausible count; it is an allocation-count question. The `shortcut:` comment covers the right
thing (`dispatch_all`'s rescan) but its arithmetic claim belongs to the uniform case and understates
the skewed case 31× (65 536 vs 2 050 048 rescans for the same job count).

**Orphaned `ToolCall` by abandonment — judgement is defensible; the docs overstate the guarantee.** I
reproduced it exactly: dropping the stream between a round's `ToolCall` item and dispatch leaves
`[User, Assistant{ToolCall c1, stop: ToolUse}]` with the tool entered **0** times, and the next
`prompt`'s first request is that orphan followed immediately by a new `User` message — which Anthropic
rejects outright (last message must be `user`) and OpenAI rejects for a `tool_calls` message with no
`tool` replies. Defensible because the alternative is worse: R21 requires dropping to preserve what
completed, so rewriting the round away behind the consumer's back breaks R2. The gap is that
`.agents/memories/tau-core.md:101-106` frames the orphan under *"A panic through `Tool::call`"*, and
closes with *"that transcript is a consequence of the specified append/drop semantics rather than a
defect"* — a claim about panics being carried over to abandonment. Two sentences distinguish the two
paths (`partial_message` refusing the orphan is R20; abandonment is R21), but the shape a real provider
receives is **not** spelled out. Since this is core's durable contract and the repair belongs to
whatever adapter maps to a provider, I report it as needing an explicit line, not as a code defect —
and not as a blocker, because core is not the component that can fix it.

**Poison recovery — clean, and R3's witness is genuine.** No guard is alive at any `await`:
`with_store` (`turn.rs:322-331`) is a non-`async` `FnOnce`, so the `MutexGuard` cannot outlive the
call; `set_config` and the `config.read()` at `turn.rs:32-36` are both plain statements. The only
lock across an `await` would be inside a caller-supplied `SessionStore` impl, which is the consumer's
contract. Recovery cannot smuggle a torn value: `into_inner` hands back the same data the panicking
thread left, and R25 asserts through *what a turn yields* on a poisoned lock, never by inspecting a
guard — with both poison recipes verified to actually poison first (`poison.rs:30-33` and `:51-54`
assert the post-poison `read()`/`lock()` still returns `Err`, which is exactly the trap the spec calls
out for a `read()`-based recipe). R3's concurrency witness is not pass-by-construction:
`calls_in_one_round_are_dispatched_together_R3` asserts `log == [start,start,end,end]`, and serialising
`dispatch_all` breaks it (see mutant table) — plus the `OverlapTool` pair is deliberately symmetric so a
serial dispatcher fails in *either* run order, and the separate `YieldTool::reversed_pair` witness
catches append-as-completed.

**Config reload (R24) — cannot be observed half-applied.** `run` copies `max_calls` out of the
`RwLock` once at `turn.rs:32-36` into a `u32`, so the turn's budget is a value, not a view; no code
path re-reads `config` during a turn (verified by mutant X2, which re-reads per round and reddens).
`set_config` takes the write guard and assigns, so a concurrent reader either sees the old or the new
value, never a mix — and the value it writes is a whole `Config`.

Both boundary cases are witnessed: a
reload mid-turn reaches only the next turn, and a reload between `prompt` and first poll *is* seen.

**Test quality — 25 mutants, 0 survivors; three witnesses are single-test-thin (S5).** Beyond the
mutants, I checked the specific mechanisms flagged by earlier review rounds as having been false green: R1's append-before-answer
ordering is now witnessed two ways, at the yield (`answer_follows_its_append_R1`, reading through
`StoreView` so core's own lock cannot mask it) and through a refused append
(`an_unwritable_answer_is_never_emitted_R1`, which is the witness that actually bites — it is the one
that catches the true reversal, because the terminal push never parks and so no consumer-side read can).
R22's thread witness records `ThreadId` on **every** poll including `Pending` ones and asserts
`log == [start,start,end,end]` first, so the tool side cannot pass vacuously; worker-thread dispatch is
caught by 32 tests.

## Verdict

**pass.** Zero blockers. My only blocker was a misreading (B1, retracted above with the correct grep
output), and nothing else in this review rose to a blocker: I built 25 mutants against 15 requirements
and **none survived**, coverage is bidirectionally complete across all 26 ids, every gate is green, and
the two judgement calls I flagged (R16's documented scope, orphan-by-abandonment) are both documented and
neither is triggered by this diff.

What remains, none of it blocking the PR:

- **S1** — `dispatch_all`'s `shortcut:` note quotes uniform-case arithmetic (`50 176` polls, mine
  reproduced) that understates the skewed case it claims to guard by ~31× in rescans
  (65 536 vs 2 050 048). Fan-out itself is cheap (50 000 jobs in 5 ms), so this is a comment-accuracy
  fix, not a performance defect.
- **S2** — "one `messages()` call per round" is short by one (measured: 4 reads for 3 rounds), in
  `turn.rs:75-76` and `.agents/memories/tau-core.md:67`.
- **S3** — three harness accessors (`recorded`, `read_count`, `set_on_drop`) have zero call sites, and
  `util.rs`'s `#![allow(dead_code)]` hides it; `read_count` is the one that would pin S2.
- **S4** — `lint:links` resolves zero links repo-wide, so its green is vacuous. Pre-existing; the config
  is right and the repo has no crawlable Markdown link.
- **S5** — R24's "snapshot on first poll" rests on 2 tests and R3's "first registration wins" on 1.
  Both are witnessed today; this is fragility against future tidy-ups, not missing coverage.
- **N1** — harness preamble and a cross-reference describe the pre-implementation tree.

Two notes for whoever shepherds the PR: the spawn prompt's `cargo test -p tau-core` is **not** a trybuild
suite (there is no trybuild; R16's compile fixtures run under `mise run test`), and `lint:links` cannot
fail today. Neither is a defect in this branch, but both mean a reported green needs the reading given
here.

## Disposition (session, after the review)

The verdict is `pass`, so these are not findings to clear before the gate. What I did with each, so the
next agent does not re-derive them:

- **S1 — fixed.** Re-measured rather than copying the reviewer's number, because the wrong figure was
  mine: instrumented the scan counter and ran a hand-rolled `block_on` (core carries no `futures-util`
  and never spawns, R22). Uniform 2_048 x 16–31 parks = 32 passes = 65_536 rescans; one job parking
  1000x = 1_001 passes = 2_050_048. 100_000 jobs in one round: 5 rescans, 4.9 ms. The note now states
  `rescans = jobs x passes`, the skewed figure, and that wall-clock is not the exposure. Instrumentation
  reverted; the suite is unchanged at 112.
- **S2 — fixed** in both places: `messages()` runs N+1 times for an N-round turn.
- **S3 — recorded, not fixed.** The three accessors stay dead; `read_count` is now named in the memory's
  gap list as the accessor that would pin the N+1 cost, which is where an agent writing the next store
  test will look. Wiring a call into it just to silence dead code would assert nothing.
- **S4 — not this branch's.** Noted here for the PR description; `lint:links` green means nothing today.
- **S5 — not touched.** Both requirements are witnessed; the mutant evidence stands. Fragility against a
  future "tidy-up" is a review-time concern, and adding a second witness for a passing requirement is
  the kind of padding the acceptance conventions reject.
- **N1 — fixed**, including the cross-reference, which pointed at `failures.rs:123` — a line inside
  `a_failed_start_of_turn_read_on_a_populated_session_keeps_the_recorded_transcript_R15`, not the
  round-append test meant. Now cites that test by name so the line drift cannot recur.
