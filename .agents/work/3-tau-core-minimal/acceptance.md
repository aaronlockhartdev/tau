# Acceptance: issue #3 — Tau core minimal

Artifact for the acceptance stage. Tests written from `spec.md` at `3987ff9`; `spec-review.md` read,
not edited. 26 requirements, all `Verify: test`, all 26 covered — 59 id-bearing tests across 11
files plus a shared fixture module at the original pass (60 `#[test]` functions, one of which is
`main.rs::every_acceptance_file_is_declared`, which tests the harness rather than `tau-core`).

Six more tests, from the pre-PR review's two spec defects and one missing witness, were added
additively by a second `test-author` pass, in the existing files — no new module, no `main.rs` edit;
with them the suite is **67 id-bearing tests and 68 `#[test]` functions**. They are recorded in
*Addendum: pre-PR review witnesses (six tests)*, which is also where their real red/green statuses
live. A count in this file that belongs to a specific scratch run keeps the number that run had, and
Coverage spells out which counts that leaves stale (`tests/acceptance/ordering.rs` is another stage's
work, added at `440318c`).

**Status: red, and the red is a compile failure, not an assertion.** There is no `crates/` in this
tree, so `use tau_core::…` cannot resolve and nothing in `tests/acceptance/` runs. That is expected
at this stage and is *not* evidence that the tests check anything; the evidence for that is separate
and is described under *Typecheck evidence* below. Read both before believing either.

**After tests-review round 1, two blockers were fixed here** — R5 asserted two mutually exclusive
things, and R16 resolved `crates/tau-core` one directory too far out. Both fixes, the evidence behind
each, and what that evidence does *not* prove are in *Fixes for the two review blockers* below. The
sections above it are the original pass; where the two disagree, this line and that section win.

## Files

| path | ids | what |
| --- | --- | --- |
| `tests/acceptance/util.rs` | — | fixtures: `ScriptedProvider`, `GatedProvider`, `FailingStore`, `SharedStore`/`StoreView`, `ExternalStore`/`StoreHandle`, seven tools, transcript/error helpers. No tests. |
| `tests/acceptance/turns.rs` | R1, R2, R17, R18, R21 | what a turn yields, what the transcript keeps, when a turn does any work |
| `tests/acceptance/dispatch.rs` | R3, R4, R6, R7, R8, R13, R14, R26 | name matching, concurrency, ordering, `Length` rejection, tool results, one registration entered twice |
| `tests/acceptance/loop_control.rs` | R5, R9, R24 | the re-ask gate, the call budget, the snapshot boundary. 4 `_R5`: the three of the original pass plus the store-as-source-of-truth witness the pre-PR review asked for |
| `tests/acceptance/streams.rs` | R19 | stream shape, `ToolCall`/`ToolResult` pairing, `Answer` or one `Err` |
| `tests/acceptance/failures.rs` | R10, R15, R20 | provider cannot start, store failures, mid-round failure and its partial. 6 `_R15` and 7 `_R20`: two and three of them from the pre-PR review pass |
| `tests/acceptance/session.rs` | R11, R12 | unseen id reads empty, sessions isolated |
| `tests/acceptance/blocks.rs` | R23 | reasoning blocks stored and replayed untouched |
| `tests/acceptance/threads.rs` | R22 | thread identity across a turn, `Send + 'static` |
| `tests/acceptance/poison.rs` | R25 | poisoned locks do not end a turn |
| `tests/acceptance/r16_compile.rs` | R16 | three fixture crates, three `cargo check` exit codes |
| `tests/acceptance/main.rs` | — | `mod` declarations for all of the above (was guard-only) |

## Coverage

Derived, per `conventions-acceptance`. Both directions are empty:

```bash
need=$(awk '/^### R/{gsub(/:/,"",$2); id=$2} /^Verify: test/{if(id!="")print id}' spec.md | sort -u)
have=$(grep -rhoE '_R[0-9]+' tests/acceptance/ | sed 's/^_//' | sort -u)
comm -23 <(echo "$need") <(echo "$have")   # uncovered: prints nothing
comm -13 <(echo "$need") <(echo "$have")   # ids naming no requirement: prints nothing
```

26 ids need a test; 26 are covered; 67 id-bearing test functions total (59 at the original pass, plus
the six in *Addendum: pre-PR review witnesses*, which is what moves R5, R15 and R20 below). Per id
(R3/R15/R19/R20 are the multi-observable headings the spec waives under Public surface):

| id | tests | id | tests |
| --- | --- | --- | --- |
| R1 | 2 | R14 | 1 |
| R2 | 2 | R15 | 6 |
| R3 | 7 | R16 | 1 |
| R4 | 1 | R17 | 1 |
| R5 | 4 | R18 | 1 |
| R6 | 2 | R19 | 6 |
| R7 | 1 | R20 | 7 |
| R8 | 1 | R21 | 2 |
| R9 | 3 | R22 | 3 |
| R10 | 1 | R23 | 2 |
| R11 | 2 | R24 | 2 |
| R12 | 2 | R25 | 3 |
| R13 | 1 | R26 | 1 |

Two numbers, both derived, both worth stating: the column above sums to 65 while the suite holds 67
id-bearing tests. The 2-test difference is `R1`, whose row still reads the original pass's 2 — the two
`_R1` ordering witnesses in `tests/acceptance/ordering.rs` (`answer_follows_its_append_R1`,
`an_unwritable_answer_is_never_emitted_R1`, commit `440318c`) belong to a different stage's pass and are
counted neither in that row nor in the Files table's id list, so a `grep`-derived R1 count reads 4.
Nothing here re-derives that file's coverage; the arithmetic is spelled out so a sum that does not match
the total does not read as a mistake in the six tests the pre-PR review pass added.

Named per the id they cover, in the file named for the behaviour. `R2`'s assertion that a stored
message keeps `stop: None` while `R19`'s asserts the event's `EndTurn` substitution lives in
`streams::answer_substitutes_end_turn_while_the_stored_message_keeps_none_R19`, which is the one
place the two legitimately disagree — that pairing is deliberate, per R19's text.

## Commands run, with their real status

| command | exit | what it proved |
| --- | --- | --- |
| `mise run test` | **101** | **red — compile failure, no tests ran.** Two errors, both `E0432: unresolved import \`tau_core\`` (`tests/acceptance/util.rs:15` and `:20`). Cargo stops before compiling the rest, so no assertion or panic is reachable in the repo. |
| `cargo nextest run --workspace --no-tests=fail` | 101 | same failure via the runner directly. |
| `cargo fmt --all -- --check` | 0 | formatted. |
| `mise run lint:md` | 0 | `rumdl`: no issues in 17 files. |
| `git status --short` | 0 | `M Cargo.toml`, `M Cargo.lock`, `M tests/acceptance/main.rs`, 10 new files under `tests/acceptance/`. Nothing committed, nothing pushed, GitHub untouched. |

The `Cargo.lock` diff is `futures` + `serde_json` and their transitive crates entering the root
package — see *Manifest change* for what I did to `Cargo.toml` and why.

### Commands re-run after the two fixes (same real status)

| command | exit | what it proved |
| --- | --- | --- |
| `mise run test` | **101** | **still red, and still only the two expected errors**: `error[E0432]: unresolved import \`tau_core\`` at `tests/acceptance/util.rs:15` and `:20`, `due to 2 previous errors`. Not one new error kind, and no assertion became reachable. |
| `cargo fmt --all -- --check` | 0 | formatted after both edits. |
| `mise run lint:md` | 0 | `rumdl`: success, no issues in 20 files. |
| `cargo test --test acceptance` in `/tmp/tau-layout` (repo layout, crate built from the surface block) | 101 | 60 test functions compile clean — 59 id-bearing plus the declaration guard. Run: 56 red, all `not implemented` at `crates/tau-core/src/lib.rs:173`; 4 green — the declaration guard, the two store-level `session` tests, and R16 (green only because that mirror has the crate). Same shape as the original pass: the fixes changed no test's colour. |
| `cargo clippy --test acceptance` in the same mirror | 0 | no warning from the acceptance target after the fixes. |

### Typecheck evidence (outside the tree — not repo verification)

Compile-failure red is weak: with `tau_core` unresolvable, my own mistakes would look identical to
the missing crate. So the test code was typechecked against a real crate built from the spec's
surface block, in a scratch workspace at `/tmp/tau-ac` that is **not** part of this repo:

- `crates/tau-core` = the spec's surface block verbatim, with the one substitution `spec-review.md`
  names (`prompt` gets `{ unimplemented!() }`), renamed to `tau-core`.
- `harness` = a mirror of this root package with the two dev-dependencies added, and my
  `tests/acceptance/*.rs` copied beside its `main.rs`.

| step | exit | result |
| --- | --- | --- |
| `cargo check -p tau-core --offline` | 0 | surface builds (2 warnings: `unimplemented!`'s unused params). |
| `cargo test -p tau --no-run --offline` | 0 | **all 59 test functions typecheck**, zero warnings from my files (rustfmt pass included). |
| `cargo clippy -p tau --test acceptance --offline` | 0 | no warnings from the acceptance target. |
| `cargo test -p tau --test acceptance --offline` | **101** | `4 passed; 55 failed` — see the per-file table. |

Per file, in scratch, against `unimplemented!()`:

| file | tests | red? | note |
| --- | --- | --- | --- |
| `turns.rs` | 8 | 8 red | all `not implemented` |
| `dispatch.rs` | 14 | 14 red | all `not implemented` |
| `loop_control.rs` | 8 | 8 red | all `not implemented` |
| `streams.rs` | 6 | 6 red | all `not implemented` |
| `failures.rs` | 9 | 9 red | all `not implemented` |
| `blocks.rs` | 2 | 2 red | all `not implemented` |
| `threads.rs` | 3 | 3 red | `not implemented` |
| `poison.rs` | 3 | 3 red | `not implemented` (the intentional poison panics appear in stderr, not as failures) |
| `session.rs` | 4 | 2 red | the 2 turn-driven ones red; see *Green in scratch* |
| `r16_compile.rs` | 1 | **green** | see *Green in scratch* |

Failure kinds: 55 panics at `crates/tau-core/src/lib.rs:173` — `not implemented`, i.e. every test
reaches `Agent::prompt` and dies there. No assertion in my suite fired, and none could: no
implementation exists to assert against.

**A red that reaches `unimplemented!()` is the strongest signal available without an
implementation.** It says the test constructed an agent, called `prompt`, and demanded an item — not
that any assertion is sharp. Sharpness was instead checked by hand against deliberately wrong
behaviour; see *Witness controls*.

### Witness controls (scratch-only file `tests/fixture_check.rs`, 11 tests, all pass)

A witness that passes against a wrong implementation is the failure mode the last two review rounds
kept finding, so the three the suite leans on hardest were measured against both a correct and a
wrong driver:

- **R3 concurrency.** `OverlapTool::pair` under `join_all`: `["start","start","end","end"]`. Polled
  serially: `["start","end","start","end"]`. The R3 test therefore distinguishes concurrent from
  serial dispatch rather than accepting either.
- **R3 order.** `YieldTool::reversed_pair` concurrently: `start,start,end(second),end(first)`, and
  `assert_interleaved` accepts. Serially: `start,end,start,end`, and `assert_interleaved` **rejects
  it** (measured via `catch_unwind`). Without that control, a dispatcher appending results as calls
  complete would pass the ordering test.
- **R24 window.** `GatedProvider`'s stream is `Pending` on its first poll and streams only after
  `release`. If it answered immediately, "after the first poll" and "after the first item" would be
  the same instant and the test could not tell the two snapshot points apart.
- **R25 premise and consequence.** A panicking write guard *does* poison an `RwLock`; a panicking
  *read* guard does **not**; a panicking `Mutex` guard does. And `unwrap()` on each poisoned guard
  panics while `PoisonError::into_inner` recovers — so R25 really can tell a recovering
  implementation from one that `unwrap()`s.
- `FailingStore::append` refuses without mutating (R19's tail-orphan agreement depends on this).
- `assert_stream`/`assert_ends_after_terminal` reject a wrong `StopReason` and items past the terminal
  one — the helpers themselves were tested, because a helper that cannot fail makes 20 tests vacuous.

The declaration guard was also exercised: with `mod threads;` commented out in scratch,
`every_acceptance_file_is_declared` fails with `["threads"]`.

## Fixes for the two review blockers

tests-review failed round 1 on two things a reviewer derived would misbehave *once `crates/tau-core`
exists*. Both are fixed. Neither could be run in this tree — the suite is still compile-red — so each
fix carries its own evidence, measured in a scratch mirror of the repo's real layout, and each says
what that evidence does not reach.

Scratch mirror used for both: `/tmp/tau-layout`, which is the layout the review says the repo has and
the original scratch (`/tmp/tau-ac`) did not: the harness is the **workspace root package**
(`name = "tau"` in `/Cargo.toml`, acceptance target at `tests/acceptance/main.rs`) with
`crates/tau-core` built from the spec's surface block as a sibling of `tests/`. `cargo metadata` in
this checkout reports the same relationship: the acceptance target's package manifest *is* the
workspace root.

### BLOCKER 1 — R5 asserted two mutually exclusive things

`loop_control::loop_re_asks_until_a_round_asks_for_no_tool_calls_R5` compared `requests[1].messages`
to `transcript(&agent, SESSION)` — a read taken **after the drain**, so it included the turn's
answering assistant message (4) — and then pinned the same request to a 3-message literal. No
implementation can satisfy both, which made the test permanently red for the wrong reason and left R5
unverified.

**What changed.** The request-time claim is kept, and witnessed at the moment it is made:

- `util.rs`: a new fixture, `SharedStore` + `StoreView` — a `SessionStore` whose state lives behind an
  `Arc<Mutex<HashMap<..>>>`, so a test can hold a handle on the transcript while `Agent::new` takes the
  store by value. An `Arc` *inside* the impl, not a handle on the agent's lock, because `Agent::store`
  is `Mutex<S>`, not `Arc<Mutex<S>>`: a test cannot get a second handle on core's lock, and any attempt
  to reach the transcript through it would be hostage to how core locks.
- `loop_control.rs`: that test now drives a `SharedStore`, and `ProviderProbe::set_on_request` — the
  dead hook the reviewer flagged — reads a `StoreView` inside `Provider::complete`, recording one
  transcript per request and asserting the record's position equals the provider's own request number.
  Both requests are then compared to their own request-time read, *in addition to* the exact-content
  literal, which stays: equality with the store alone would also be satisfied by a core that sent an
  empty `messages` to a store that read empty, so the literal is what pins *which* three messages. The
  `MemoryStore` of the original construction is gone from this test only; every other file keeps it.
- The post-drain read survives as two small assertions with different jobs: `transcript(&agent,
  SESSION).len() == 4` says the finished transcript really did grow past what request 2 carried, and
  `view.messages(SESSION) == transcript(&agent, SESSION)` is wiring — the handle the hook read is the
  store `Agent` holds, read here through core's own lock.

`dispatch.rs`, `streams.rs`, `turns.rs`, `session.rs`, `blocks.rs`, `failures.rs`, `poison.rs`: every
`transcript(` site was checked against how it is used. Eleven compare a transcript to a **literal** —
a post-drain read is correct there, because the assertion is about the finished store. The only site
that ever compared a transcript against a **recorded request** was the R5 one. The request-vs-literal
comparisons in `session.rs:130`, `blocks.rs:47`, `turns.rs:275` and `dispatch.rs` are all request-time
already, because in each of those turns the request *is* the last thing before the turn ends — a
control in the scratch file (`second_turn_request_is_the_request_time_transcript_not_the_post_drain_one`)
measures the R18 shape and shows that request is 3 while the post-drain store is 4, i.e. those tests
would have hit this trap had they read the store as the expected value.

**Evidence.** `/tmp/tau-layout/tests/r5_witness_controls.rs` (scratch only, not in the repo) is a
spec-shaped stand-in loop — correct except at one mutated step per mode — plus the R5 assertions
verbatim. Measured (`R5_MODE=<mode> cargo test --test r5_witness_controls -- --nocapture`):

| mode | requests lens | witness lens | result |
| --- | --- | --- | --- |
| `Correct` | `[1, 3]` | `[1, 3]` | every R5 assertion passes; **the OLD post-drain assertion fails** — the reviewer's measurement, reproduced on the new fixture |
| `RequestFromTurnStart` (transcript read once, reused) | `[1, 1]` | `[1, 3]` | request-time equality fails |
| `RequestDropsResults` (Role::Tool filtered out) | `[1, 2]` | `[1, 3]` | request-time equality fails |
| `RequestAddsSynthetic` (a `Role::System` prepended) | `[2, 4]` | `[1, 3]` | request-time equality fails |
| `RequestClippedToLast` (only the newest message) | `[1, 1]` | `[1, 3]` | request-time equality fails |
| `AppendResultsAfterReasking` (next request built from in-memory answers; results appended after the call) | `[1, 3]` | `[1, 2]` | request-time equality fails **while the literal passes** |
| `RequestOmitsStoredRound` (request built from a view that drops the round) | `[1, 2]` | `[1, 3]` | request-time equality fails |

The last row above the line is the one that justifies the fixture rather than only the literal: that
implementation sends the right content and leaves the right final transcript — every
store-after-the-fact assertion in the suite is green — and only a read taken during the request sees
that the store did not yet hold those results. That is R5's "nothing added, nothing dropped, no
private view", and it is unreachable from a post-drain read.

Deadlock independence, also measured in that file
(`store_guard_held_across_the_provider_call_does_not_block_the_witness`): with the stand-in holding
the store's outer lock across an `await` — the shape `Agent::store: Mutex<S>` would take if core held
its guard across `complete` — the `StoreView` read still succeeds, because no guard from
`SharedStore::messages` escapes the call. The counterfactual is measured in the same test with
`try_lock`: a witness that went through the outer lock *is* blocked by that held guard. So this
witness does not assume core releases `Mutex<S>` before calling the provider, and it does not put two
locks on the same data.

**What this does not prove.** The stand-in is my loop, not core's; a request-time read still cannot
say *why* the store read that way. R5's other half — that a round's presence of `ContentBlock::ToolCall`
decides whether the loop continues — is the two sibling `_R5` tests and is untouched by this change.
`SharedStore` is a second `SessionStore` implementation, so R11/R12/R2's store-level assertions are
still only asserted through `MemoryStore`; the new one exists to witness a moment, not to broaden the
store contract. And the R5 test now depends on `set_on_request` firing exactly once per request, which
is fixture behaviour, not core behaviour.

### BLOCKER 2 — R16 resolved the crate path one directory too far out

`r16_compile.rs::tau_core_path` did `Path::new(env!("CARGO_MANIFEST_DIR")).parent()` before joining
`crates/tau-core`. The harness **is** the workspace root package here, so that resolved to
`<repo>/../crates/tau-core`.

**What changed.** `tests/acceptance/r16_compile.rs` — the `.parent()`/`.map(...)/.expect(...)` chain
became `.join("crates").join("tau-core")` off the manifest dir; the `.expect("harness package sits
inside the workspace root")` is gone with it, since nothing can fail there any more. The `assert!`
below it, which is what actually reports a missing crate, is unchanged in text. The `TAU_CORE_PATH`
escape hatch above is unchanged. The doc comment now records *why* the manifest dir is the right base,
so the `.parent()` does not come back.

**Evidence.** In `/tmp/tau-layout`, with the repo's fixed file copied in:

| run | result |
| --- | --- |
| `cargo test --test acceptance every_agent_names_its_own_provider_call_budget_R16` | **ok** — exits green in the repo's real layout |
| same test in a copy with the old `.parent()` restored | **FAILED** — `R16 cannot be decided: no tau-core crate at /private/tmp/crates/tau-core` |
| diagnostics dumped from the fixture runs | positive control exit `0`; two-arg `Agent::new` exit `101` with `error[E0061]: this function takes 3 arguments but 2 arguments were supplied` at `src/main.rs:6:18`; `Config::default()` exit `101` with `error[E0599]: no associated function or constant named \`default\` found for struct \`Config\`` at `src/main.rs:5:27`, and both errors point into `crates/tau-core/src/lib.rs` — the fixture now reads the crate at the corrected path |
| root `Cargo.toml` given `[workspace] members = ["crates/tau-core"]` (the impl stage's shape) and the same test re-run | **ok** — the empty `[workspace]` table each fixture writes still holds |

**What this does not prove.** The corrected path still depends on `crates/tau-core` existing, so
until the impl stage adds the crate *and* the `path` dev-dependency the R16 test is unreachable behind
the suite-wide `E0432`. And the crate's location in the impl stage is their decision: if they land it
somewhere other than `crates/tau-core` under the root manifest, this path needs `TAU_CORE_PATH` —
which is what the hatch is for, and the failure message names it.

## Manifest change (called out, as instructed)

`Cargo.toml` gained a `[dev-dependencies]` section and a comment block:

```toml
[dev-dependencies]
futures = { version = "0.3", default-features = false, features = ["std", "executor"] }
serde_json = "1"
```

The feature set is exactly the spec's design table's, character for character. Nothing was added to
`[dependencies]` and no third crate was introduced. Two notes:

- `tau-core` itself is **not** listed. A `path` dependency on a directory that does not exist fails
  every cargo command in the workspace, including the declaration guard's — the tree would go from
  "compiles, guard green" to "cargo cannot even start". The impl stage adds
  `tau-core = { path = "crates/tau-core" }`; that line is what makes `use tau_core::…` resolve, and
  it is theirs to write.
- Without these two lines the red was 7 errors (`unresolved import \`futures\``, `serde_json`). With
  them it is the 2 `tau_core` errors above — one cause, the one the impl stage resolves.

Measured on this toolchain against the exact feature set: `futures::stream::select_all`,
`StreamExt::next` and `FutureExt::now_or_never` compile; `futures::join!` fails with
`E0433: cannot find \`join\` in \`futures\``. The spec's claim about what `std` + `executor` gives and
withholds is correct, and my suite reaches for none of the macros.

## Gaps

Nothing was reclassified to `manual`; all 26 stay `Verify: test` and all 26 have a test. What the
human should know:

1. **R11/R12 are partly store-internal, and two of their tests are true today.**
   `session::a_session_exists_at_its_first_append_R11` and
   `sessions_in_one_store_are_isolated_R12` call `MemoryStore`'s inherent methods directly and need
   no `Agent::prompt`, so they pass in scratch (`ok`) rather than being red. They are the R11/R12
   assertions R11 explicitly says to make "through that implementation", but **they cannot go red at
   the impl stage**: a `MemoryStore` bug in `append`/`messages` would also break every turn-driven
   test, so nothing new is pinned that isn't already pinned elsewhere. The two turn-driven tests in
   the file *are* red and do carry the requirement. Kept because R11/R12 name the store-level
   behaviour; flagged because "covered" flatters them.

2. **R16 needs `crates/tau-core` to exist, and its scope is the two named items.** The test compiles
   three consumer crates against the real crate, so it cannot decide anything until `tau-core` is
   there; today it would report `R16 cannot be decided: no tau-core crate at …` rather than pass. I
   deliberately did **not** add a placeholder crate: a stand-in whose `Config` happens to lack
   `Default` passes R16 having never looked at `tau-core`, which is precisely the false green the
   guard in `main.rs` exists to prevent. Verified in scratch against a real build of the spec surface:
   positive control exits 0; the two-argument `Agent::new` fixture exits 101 with
   `E0061: this function takes 3 arguments but 2 arguments were supplied`; the `Config::default()`
   fixture exits 101 with `E0599: no associated function or constant named \`default\` found for
   struct \`Config\` in the current scope`. Both match the diagnostics R16 states. As R16 says itself,
   no fixture can see a constructor it does not name — `Agent::with_defaults(provider, store)` would
   defeat the wider promise and leave all three fixtures as expected — so no test here reaches for
   it, and none can.

   **Fixture placement, measured** (the question the brief raised). Fixtures are written to
   `std::env::temp_dir()`, not into the tree, and each generated manifest carries an empty
   `[workspace]` table. Four cases measured:

   | root manifest | fixture has `[workspace]` | exit |
   | --- | --- | --- |
   | no `[workspace]` (today's root) | no | 0 |
   | no `[workspace]` | yes | 0 |
   | `[workspace] members = ["crates/tau-core"]` (impl stage) | no | **101** — `failed searching for potential workspace` |
   | `[workspace] members = ["crates/tau-core"]` | yes | 0 |

   So nesting is safe *today* only by accident and unsafe *then* unless the empty table is present,
   which the test always writes — that is why the positive control is a control and not a decoy. Temp
   dir on top of that so three generated crates do not drop three orphan `Cargo.lock` files into a
   tracked directory. Not a gap; recorded because the brief asked for the measurement.

   *Updated by the round-1 fix:* the crate path this test resolves is `crates/tau-core` **under the
   harness manifest dir** — the `.parent()` that pointed outside the repo is gone, and the four
   placement cases above were re-measured through the corrected path (see *BLOCKER 2*).

3. **R16 does not exercise `DEFAULT_MAX_CALLS` beyond naming it.** R16 says "nothing further is
   claimed of it", and the positive control merely passes it to `Config::new`, which does prove the
   constant exists with a usable type. A fixture that implemented `Provider` to call `build` for real
   would have to declare `async-trait` and `futures-core` in a generated manifest — a dependency
   decision this stage does not own. Generic bodies are type-checked at definition, so the
   `Agent::new` call is checked without instantiating one.

4. **R22: no test can show the absence of a spawn.** As written into the requirement — thread identity
   across a turn and `Send + 'static` are the assertable consequences; "core never spawns" is
   rationale. `threads.rs` additionally checks a *tool* that returns `Pending` records the driving
   thread on each poll, which is what a worker-thread dispatcher would get wrong.

5. **R21's "nothing that had not already been appended is appended" is asserted at one drop point.**
   `abandoned_turn_keeps_completed_rounds_and_records_no_partial_R21` drops after the second round's
   first delta and checks the transcript, the request count (2), and that the provider's stream was
   dropped (`Drop` count equals the two streams handed out). Abandonment at other points in a turn is
   not enumerated; one point plus the never-polled case covers the two clauses R21 defines.

6. **R18 and R5 assume an append-log store.** Both are asserted through `MemoryStore` as the spec
   scopes them ("whose `messages` is the append log read verbatim"). A compaction-aware store would
   need the derived-replay path that is issue #6's; no test here claims otherwise.

7. **Nothing asserts a provider's back-pressure obligation.** The surface documents it (`complete`
   must not buffer unbounded frames) and no requirement lists it, so no test exists for it. Not
   reclassified — there is simply no requirement to cover.

8. **The R5 witness reads the store from inside `Provider::complete`, which is a stronger probe than a
   real provider needs.** It is safe — `SharedStore` never lets a guard escape `append`/`messages`, so
   it cannot block on however core locks (measured, *BLOCKER 1*) — and it is not a *second* turn, which
   the spec's out-of-scope note about concurrent turns on one `Agent` forbids and this is not. But it
   does mean the R5 test now leans on a fixture property: `set_on_request` fires once per request, and
   a store implementation whose `messages` blocks on a lock core holds would have to be a *different*
   store for this test to hang. A future store fixture that keeps its state directly inside the outer
   lock would need this test reworked, not just swapped in. Recorded because it is the one place in the
   suite where a provider reaches for the transcript.

   *Added by the pre-PR review pass:* the second `_R5` witness (`loop_control::second_request_carries_what_the_store_holds_not_what_the_loop_remembered_R5`)
   reaches the transcript from the **test**, between two polls, through `ExternalStore`'s handle. Same
   safety argument — no guard escapes that store either — and it adds no new dependency on
   `set_on_request`, which the original witness keeps using.

9. **No test pins *how many times* the loop reads the store.** R5 says what a request must equal *at
   the moment of the call*; nothing in the suite, and nothing in the requirement, constrains the number
   of `SessionStore::messages` calls a turn makes. That is why the store-as-source-of-truth witness
   reads the store itself rather than counting core's reads: an implementation that reads once per turn
   and one that reads once per request can both satisfy every count assertion here, and only the
   request-time content distinguishes them — which is what that test asserts. Related and deliberate:
   no attempt was made to land an external append *during* a `Provider::complete` await, because that
   needs the provider hook to hold a `SessionStore` across a park; R5's "at that moment" does not say
   whether a write racing the await must appear, so the test pins only the interval *between* requests,
   where the answer is unambiguous.

10. **A mid-turn `messages` failure after the first is untestable through the public surface.** R15
    covers a `messages` `Err` at the start of a turn. Whether a turn makes any *later* read is core's
    choice — no requirement names a read count — so no acceptance test can select "the second read"
    without asserting that count, which pins an implementation detail rather than a requirement. This is
    not hypothetical: the first draft of
    `failures::a_failed_start_of_turn_read_on_a_populated_session_keeps_the_recorded_transcript_R15`
    used `FailingStore::fail_messages([1])` after a successful turn, and it went red against an
    implementation that reads the store per request — the reading R5's `_R5` witnesses exist to force —
    failing a *different* read for a *different* reason. The shipped test uses a store whose `messages`
    always refuses instead (see *Fixture fragility* under the addendum), which pins the requirement's
    "transcript stays at its pre-turn contents" clause whichever read point core chooses. If a human
    wants a mid-turn read failure covered, R15 has to name the read first.

## Things in the spec I believe are wrong or under-specified

Findings, not workarounds. Six review rounds have each found real defects; this is what surfaced
while trying to write the tests. One is a substantive error in the surface block's rationale; the
rest are notes for the impl reviewer.

1. **`Tool::call` cannot produce a `'static` future, and the rationale under the surface block says
   it can.** The paragraph after the block reads: *"`tools` is `Arc` rather than `Box` so a round's
   tool futures can own their tool and still be `'static` for the stream — verified on this
   toolchain."* With `async_trait` on `async fn call(&self, args: &serde_json::Value)`, the desugared
   signature is
   `call<'a, 'b>(&'a self, args: &'b Value) -> Pin<Box<dyn Future<Output = _> + Send + 'a + 'b>>`.
   The borrow of **`args`** is in the future's lifetime, so owning the `Arc<dyn Tool>` is not enough:
   the args borrow is what blocks `'static`, and `Box` versus `Arc` does not touch it. Measured in
   scratch — boxing `tool.call(&json!({}))` into a `Vec` to hand to a helper fails with
   `E0716: temporary value dropped while borrowed` (*"requirement that the value outlives `'static`
   introduced here"*, pointing at `args: &serde_json::Value`), and the same future cannot cross a
   function boundary (`E0597`).

   It is survivable: core can hold the `Value`s in its own frame and poll borrowed futures there,
   which is what `join_all` over a slice of borrowed args does, and my fixtures exercise exactly that
   shape — so no requirement is untestable and nothing here blocks. But the stated rationale names the
   wrong field, and an implementer following it toward `Vec<Pin<Box<dyn Future + 'static>>>` hits
   E0597/E0716 and may then reach for an owned-args variant that changes `Tool` in an issue whose
   scope says per-tool dispatch and tool payloads are out of scope. Two candidate fixes: correct the
   note (the constraint is `args`, not `Box`/`Arc`), or take `args: Value` by value if a `'static` tool
   future is genuinely wanted. Both are the human's call; I did neither.

2. **The `append`-returns-`Err`-leaves-the-session-unchanged promise is unenforceable in types, and
   one R19 test rests entirely on it.** R19 names the promise and R15/R19 depend on it for the
   transcript/event agreement. Nothing in `SessionStore` can express it, so the only enforcement in
   this suite is behavioural: `streams::orphans_appear_only_at_the_tail_of_a_failed_result_append_R19`
   compares stored results to emitted results, which is the right assertion but would be *satisfied*
   by a fake that pushed and failed only if the store and the stream disagreed in the same direction.
   My `FailingStore` refuses **before** delegating, and `fixture_check.rs` measures that a refused
   append mutates nothing. Recorded so the impl reviewer treats a store that writes then errors as
   breaking R19 even if the suite stays green.

3. **R3's heading does not restate that `Event::ToolCall` items are ordered, so R3 and R19 must be read
   together to get one answer.** R19 says it explicitly ("all emitted in call order before the first
   `Event::ToolResult`"), R3 covers the same round without repeating it. `dispatch.rs` and `streams.rs`
   agree because I took R19's sentence as normative. One clause in R3 would remove the need to
   cross-reference; not a defect, and no change requested.

4. **Two `Verify: test` requirements are only weakly pinned, and "covered" flatters them** (elaborated
   as gap 1): R11's and R12's store-level halves call `MemoryStore` directly and are green before any
   implementation exists, so they cannot fail at the impl stage. If the human wants those ids to carry
   real risk, the fix is a second `SessionStore` implementation to assert the contract against —
   which is issue #6's material, not this one's. I left both in because R11 names the assertion
   explicitly; reporting them is the honest part. (Round 1 added `util::SharedStore`, which *is* a
   second implementation, but it exists to witness a moment for R5 and asserts nothing about the store
   contract, so it does not change this finding.)

5. **`Config`'s shape reads contradictory until you notice R16 needs it.** `#[non_exhaustive]` with a
   `pub max_calls` field means field *reads* compile from the harness while struct-literal
   construction does not. That is precisely what makes R16 decidable (a fixture can name the field and
   still be forced through `Config::new`) and what makes R24's snapshot test writable. Noted only
   because the combination looks accidental. No change requested.

6. **R5's sentence is fine; my first test of it was not.** "`CompletionRequest.messages` is exactly
   `store.messages(session)` at that moment" has only one defensible reading — the moment the request
   went out — and the round-1 blocker was my own post-drain read, not the spec's wording. Worth one
   clause for the impl reviewer all the same: the requirement pins *when* the transcript is read as
   well as what it must equal, so building a request from anything other than a read taken for that
   request (a cached turn-start copy, an in-memory answer list) fails R5 even when the final transcript
   is right. No spec change requested.

## What the impl stage should expect

- The suite's only unresolved symbol is `tau_core`. Adding
  `tau-core = { path = "crates/tau-core" }` to the root `[dev-dependencies]` is the whole bridge.
- `ContentBlock::ToolCall(ToolCall)` is constructible from outside the crate today; the block
  comment calling `ToolCall` non-constructible is stale (see the "fixed differently" entry in
  `spec-review.md`). Nothing depends on that comment.
- `SessionStore` has no trait bound on `Send`/`Sync`, and `Agent::store` is `Mutex<S>`, so a store
  must be `Send` for `prompt`; `FailingStore` is plain `Send`, no `Sync` tricks.
- `ProviderEvent::Completed` must be the dispatch gate; `streams::core_stops_polling_the_provider_stream_at_completed_R19`
  streams items *past* `Completed` that surface as an error if polled, so a loop that keeps reading
  fails on stream shape rather than by being subtly wrong.
- One fixture hook the review called dead is now live: `ProviderProbe::set_on_request` is what the R5
  request-time witness runs on. `set_on_drop`, `FailingStore::recorded`/`read_count` and `Round.calls`
  are still uncalled and were left in place on instruction — deleting a helper as cleanup is not this
  stage's call, and `set_on_drop`/`read_count` are the obvious instrumentation if a later round has to
  chase an R21 or R15 failure.
- `util::SharedStore`/`StoreView` is new and used by exactly one test (R5). It is a second
  `SessionStore` implementation: if the impl stage gives `SessionStore` a supertrait or a new required
  method, that fixture is a second place to update, not one.
- The pre-PR review pass added a **third** `SessionStore` impl, `util::ExternalStore`/`StoreHandle`, so
  that cost is now three places, not two. See *New fixture* under the addendum for why a *writable*
  handle was needed and how it differs from `StoreView`.
- `FailingStore::fail_messages([n])` encodes core's read count — safe only when the test's turn is the
  first read in the process, and `transcript(&agent, ..)` cannot read back a store whose `messages`
  fails. Both are spelled out under *Fixture fragility* in the addendum; they are the two traps a new
  `_R15` author is most likely to fall into.

## Addendum: R26

R26 was added to `spec.md` at `6051c5c`, after the suite above was written, when the human rejected the
`Arc`-vs-`Box` rationale under the surface block as unenforceable — an implementer is constrained by
tests and interfaces, not prose. It became a requirement because a round naming one registration twice
is the behaviour `tools: Vec<Arc<dyn Tool>>` exists for, and no existing test produced that shape:
R3's witness registers *two* tools.

`dispatch::one_registered_tool_named_twice_in_a_round_dispatches_both_calls_R26`, with one additive
fixture, `ScheduledTool`, which reads its park count from the call's own `args` so a single registration
can finish two calls in reverse of call order. That mattered: with one registration and equal parks the
calls finish in poll order, and a dispatcher appending results as calls complete would store them in
call order by accident.

Discrimination was measured against a spec-shaped stand-in loop in the scratch mirror, varying only the
dispatch step: the spec-shaped dispatcher passes; appending as each call completes fails the stored
call-order assertion; one future per registration fails with one entry instead of two; re-running the
first call's future fails the args-pairing assertion.

Not claimed: entry order is asserted as a multiset, so nothing here constrains the order the two entries
are *entered* in, and no test fails *because* someone used `Box` — it fails because a `Box`-shaped
dispatcher cannot enter one registration twice. Derivation re-run after the addition: 26 ids marked
`test`, 26 covered, both `comm` directions empty.

## Addendum: pre-PR review witnesses (six tests)

The pre-PR review failed with two spec-reading defects and one missing witness. Six tests were added
in a second `test-author` pass, all **additive**: `git diff --numstat` over `tests/acceptance/` is
318/157/87 insertions in `failures.rs`/`loop_control.rs`/`util.rs` with **zero deletions**, no existing
test body edited, no new module, `main.rs` untouched, and
`every_acceptance_file_is_declared` still passes.

**Where the red comes from, and what is not wrong.** Three of the six are red, and they came from the
review's two defects: R5's store-as-source-of-truth (a request assembled from a transcript the loop
carried since its first poll) and R20's empty-delta-vs-no-delta collapse. **`spec.md`'s R5 and R20
sentences were correct as written** — R5 pins `CompletionRequest.messages` to
`store.messages(session)` *at that moment*, and R20 spells the partial as
`vec![ContentBlock::Text(t)]` for `t` the concatenation, with empty `content` only "if none arrived".
Both reds are therefore **implementation defects the new tests pin, not requirement changes**, and
`spec.md` stays untouched. The same holds for the green witness in item 3: it pins behaviour R2, R15
and R19 already mandate.

Statuses below were measured against `crates/tau-core` at `0806a78`. A coder is editing that crate
concurrently, so re-run before treating any colour as current.

| test | file:line | colour | mechanism |
| --- | --- | --- | --- |
| `second_request_carries_what_the_store_holds_not_what_the_loop_remembered_R5` | `loop_control.rs:219` | **red** | request 2 carries 3 messages; the store holds 4 — the loop's `transcript` was seeded at turn start and never re-read |
| `an_empty_text_delta_before_a_provider_error_records_one_empty_text_block_R20` | `failures.rs:507` | **red** | `content: []` where one `ProviderEvent::Text("")` arrived; `partial_message` keys on `arrived.is_empty()` |
| `an_empty_text_delta_before_the_stream_ends_records_one_empty_text_block_R20` | `failures.rs:580` | **red** | same collapse through the no-`Completed` door |
| `a_failed_round_with_no_text_delta_records_no_content_R20` | `failures.rs:623` | green | the other half of that pair: `content == vec![]` when no text delta arrived at all |
| `a_refused_tool_bearing_assistant_append_dispatches_nothing_R15` | `failures.rs:657` | green | pins append-before-dispatch for a tool-bearing round; three mutations kill it |
| `a_failed_start_of_turn_read_on_a_populated_session_keeps_the_recorded_transcript_R15` | `failures.rs:103` | green | pins "pre-turn contents" for a failed start-of-turn read on a session that holds history |

```bash
mise run test                                                  # 1 — 39 passed, 2 failed, fail-fast at 42/112
cargo nextest run --workspace --no-tests=fail --no-fail-fast   # 101 — 112 run: 109 passed, 3 failed
cargo fmt --all -- --check                                     # 0
cargo clippy --workspace --all-targets -- -D warnings          # 0
```

`mise run test` is fail-fast and stopped before the `_R5` red, so read that run as "two visible", not
"two total"; the `--no-fail-fast` line is the full picture. All 44 `tau-core` unit tests stayed green.

**The R5 witness.** The original `_R5` reads the store and cannot tell a per-request read from a cached
copy, because nothing the loop appends differs from what the loop *plans* to append. This one needs a
message that never passed through the loop, so `StoreHandle` appends a `Role::User` message into the
agent's own session between the first `Event::ToolResult` and request 2. The window is deterministic,
not racy: core parks at a non-terminal `emit` until the consumer takes the item, so a consumer that
takes that result is standing between the result's append and the next request. It then asserts both
halves — `requests[1].messages` equals the store read inside `complete`, *and* the four-message literal
in append order — plus the finished transcript.

**The R20 pair is jointly satisfiable.** All three R20 tests pass together once the one bit the
concatenation cannot carry is present — whether any `Text` delta arrived — so they are not two readings
of the requirement in competition. Measured: `arrived: String` plus a `saw_text` flag turns all three
green. That flag ripples into the impl's own unit tests (4 × `E0061` at `crates/tau-core/src/tests.rs:729`
and `:734`). If a human instead rules that an empty delta collapses to `vec![]`, the two red tests
change and R20 gains a clause naming an empty delta — an acceptance decision, not mine.

**Mutation witnesses** (run in a throwaway copy of the tree under `/tmp`, since deleted; production in
the worktree was never touched). Mutant A moves `dispatch_round` before the round's assistant append
and leaves that append and its error path exactly where they are: `failures.rs:657` fails on
*"R15/R19: a round that was never recorded dispatches nothing, so its tool is never entered"*, and
under A the whole suite fails only that test plus the three intended reds, so nothing else was needed
to kill it. Two stronger variants, both killed identically: **B** emits `ToolCall`/`ToolResult` before
the append too, catching an impl that only emits late; **C** appends the round after its results,
catching a late-but-still-pre-loop append. Reverse and supporting controls: **D** reads the store per
request — `loop_control.rs:219` goes green with nothing else reddening, which is what makes that test a
single-mechanism witness; **F** appends the prompt before the start-of-turn read — `failures.rs:103`
goes red on its transcript assertion, so that green test is not a tautology; **G** always records one
`Text` block — `failures.rs:623` goes red, which is the counterpart control for the R20 pair.

### New fixture: `util::ExternalStore` / `StoreHandle`

A `SessionStore` whose state sits behind an `Arc` inside the impl (the same reason `SharedStore` does:
`Agent::new` takes `S` by value and `Agent::store` is `Mutex<S>`, so the store itself is the only place
a second handle can live) and whose `StoreHandle` can **write**. That is the difference from
`StoreView`, which stays deliberately read-only: R5's claim is about the store, so showing it needs a
message that arrived through the store and not through the loop, and giving `StoreView` an `append`
would let a fixture write where the test means to say *a consumer* wrote. Used by exactly one test
(`loop_control.rs:219`).

Cost, stated plainly: this is a **third** `SessionStore` implementation in the harness — after
`MemoryStore` (core's) and `SharedStore` — so a supertrait or a new required method on `SessionStore`
is now three places to update, not two. Its locking shape matches `SharedStore`'s (no guard escapes
`append`/`messages`), which is what lets a test append while the turn is parked between two polls
whichever way core takes its `Mutex<S>`.

### Fixture fragility

Two traps in existing fixtures, found while writing these tests and worth a line for the next `_R15`
author:

- **`FailingStore::fail_messages([n])` encodes core's read count.** The index is the *n*th read across
  the whole test process, so it is only safe when the test's turn is the first read. A test that runs a
  successful turn first and then fails read 1 is asserting how many reads core makes — which no
  requirement does — and an implementation that reads the store once per request shifts the numbering
  and fails a different read for a different reason. Measured, not theorised: that is exactly how the
  first draft of `failures.rs:103` behaved, which is why it uses a store whose `messages` always
  refuses instead. Related deferred should-item SH2 (`read_count` still uncalled): if that hook is ever
  used to pin a count, the requirement behind it must name one first.
- **`transcript(&agent, ..)` cannot read back a store whose `messages` fails.** The helper goes through
  `SessionStore::messages`, so on such a store it reports the fixture's own refusal rather than the
  transcript. `failures.rs:103` reads the delegated `MemoryStore` through its inherent method instead,
  with a comment saying why; the same applies to any future always-failing-read store.
