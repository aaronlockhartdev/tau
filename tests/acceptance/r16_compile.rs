//! R16: every agent names its own provider-call budget, decided as a compile fact about two named
//! items. Three trybuild fixtures against one shared target dir; the full rustc diagnostic of each
//! compile-fail is pinned in its `.stderr` snapshot.
//!
//! What the snapshots buy over grepping stderr for an error code: `stderr.contains("E0061")` passes
//! if that code shows up for any reason at all — a typo in the fixture, an unrelated arity error, a
//! missing dependency. A snapshot fails on any of those, so a green run says the diagnostic rustc
//! actually produced is the one that names `Agent::new`'s arity or `Config`'s missing `Default`.
//! Regenerate deliberately: `TRYBUILD=overwrite cargo test`, then read the diff.
//!
//! The fixtures live beside this file rather than in a generated scratch tree: trybuild writes one
//! scratch project for the whole package (`target/tests/trybuild/<pkg>`, one `[[bin]]` per fixture),
//! so `tau-core` and its dependency graph are built once and reused warm, and a crashed run leaves
//! nothing outside `target/` to clean up.
//! That also drops the hand-rolled manifest writing, temp-dir root management, and the
//! `TAU_CORE_PATH` override this file used to carry — trybuild resolves `tau-core` from this
//! package's own `[dev-dependencies]`, which is the same crate the other acceptance modules import.
//!
//! The workspace trap this replaces has not gone away, only moved: the scratch project lives inside
//! this tree (`target/tests/trybuild/<pkg>`), and a nested manifest that cargo attributes to the root
//! workspace but that is not a member fails every compile with exit 101, "current package believes
//! it's in a workspace when it's not" (reproduced by hand at this head). trybuild's generated
//! manifest carries its own `[workspace.dependencies]` table, which makes it a workspace root and so
//! ends the attribution; deleting that table from the generated file brings exit 101 straight back.
//! Worth knowing because the trap's failure mode is a false green: every fixture "fails", and each
//! negative reads as a pass. The positive control is what catches that, which is why it runs first.

/// R16: `Agent::new` takes a `Config` whose `new` names `max_calls`, and `Config` has no `Default`.
///
/// The positive control first: three-argument `Agent::new` with `Config::new(DEFAULT_MAX_CALLS)` must
/// build, or the two negatives below are only a broken toolchain. trybuild runs the fixtures in the
/// order the calls appear and reports each one's verdict, so a toolchain or scratch-project fault
/// lands first on the line the reader has to look at: `[should pass] ... error`. Then each forbidden
/// path must fail, and fail with the diagnostic that says why — E0061 for the arity, E0599 for the
/// missing `Default`.
///
/// The scope is what the fixtures can see: these two names. They cannot decide the wider promise
/// that core invents no budget-free way to build an agent — a hypothetical
/// `Agent::with_defaults(provider, store)` would defeat that promise and leave all three fixtures in
/// their expected state. R16 says so itself; no test here reaches for it.
#[test]
fn every_agent_names_its_own_provider_call_budget_R16() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/pass/r16_three_arg_new.rs");
    cases.compile_fail("tests/ui/fail/r16_two_arg_new.rs");
    cases.compile_fail("tests/ui/fail/r16_config_default.rs");
}
