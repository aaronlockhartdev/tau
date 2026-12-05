// Acceptance tests for the whole workspace. This is the only test target the loop
// runs (`mise run test`), and the path `.agents/skills/conventions-acceptance/` names.
//
// cargo discovers ONE target here: this file. A sibling `.rs` file that `mod` does not
// name is never compiled, and its absence produces no error, no warning, and a green
// `mise run test` — the silent pass this file exists to prevent. So every test-author
// adds its file here, and the guard below catches a forgotten line.
// R-id suffixes: `test_..._R1` is the house naming rule, and a requirement id is an acronym.
// `allow` rather than `expect`: whether this fires depends on which test files sit beside this one,
// so an unfulfilled expectation would be a false alarm on a tree whose tests are all snake_case.
#![allow(
    non_snake_case,
    reason = "test names end in the requirement id, e.g. `prompt_answers_R1`"
)]

// Issue #3, `tau-core` minimal. Fixtures first: every other file is a module of fakes over
// `tau_core`'s public surface, which `crates/tau-core` now implements. The suite was written before
// that landed, when the whole target failing to compile was the stage's expected state.
mod util;

mod blocks;
mod dispatch;
mod failures;
mod loop_control;
mod ordering;
mod poison;
mod r16_compile;
mod session;
mod streams;
mod threads;
mod turns;

/// Every `.rs` file beside this one must be declared above, or cargo silently skips it.
/// Lives here rather than in a module file because an undeclared module file cannot
/// report its own absence.
#[test]
fn every_acceptance_file_is_declared() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/acceptance");
    let src = std::fs::read_to_string(dir.join("main.rs")).expect("read main.rs");

    let mut missing = Vec::new();
    // shortcut: one level deep only, matching how `mod <name>;` resolves. A nested
    // module tree needs its own recursion here; upgrade if the tree ever grows one.
    for entry in std::fs::read_dir(&dir).expect("read tests/acceptance") {
        let path = entry.expect("read dir entry").path();
        if path.extension().is_none_or(|e| e != "rs")
            || path.file_name().is_some_and(|n| n == "main.rs")
        {
            continue;
        }
        let stem = path
            .file_stem()
            .expect("file stem")
            .to_string_lossy()
            .into_owned();
        let declared = src
            .lines()
            .any(|l| l.trim().replace(" ", "") == format!("mod{stem};"));
        if !declared {
            missing.push(stem);
        }
    }

    assert!(
        missing.is_empty(),
        "declared in tests/acceptance/main.rs as `mod <name>;`, or cargo will not compile them: {missing:?}",
    );
}
