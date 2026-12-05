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

// Each subsystem has its own directory, mirroring `.agents/memories/`, and declares its files in
// that directory's `mod.rs`.
mod tau_core;

/// Every `.rs` file in the tree must be declared by the `mod.rs` of the directory holding it — or,
/// at the root, by this file — or cargo silently skips it. Lives here rather than in a module file
/// because an undeclared module file cannot report its own absence.
#[test]
fn every_acceptance_file_is_declared() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/acceptance");
    let mut missing = Vec::new();
    check_declarations(&root, "main.rs", "", &mut missing);

    assert!(
        missing.is_empty(),
        "each must be declared as `mod <name>;` in the `mod.rs` of its directory (`main.rs` at the \
         root), or cargo will not compile them: {missing:?}",
    );
}

/// Check `dir`'s `.rs` files against the declarations in `dir/<decl>`, then descend. `prefix` labels
/// a miss with the path a reader can cd to. A subdirectory declares itself as `mod <name>;` in its
/// own `mod.rs`, which is what makes cargo compile it at all; the same rule one level up is what
/// makes `mod.rs` itself compile.
fn check_declarations(dir: &std::path::Path, decl: &str, prefix: &str, missing: &mut Vec<String>) {
    let src = std::fs::read_to_string(dir.join(decl))
        .unwrap_or_else(|e| panic!("read {prefix}{decl}: {e}"));

    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("read {prefix}: {e}")) {
        let path = entry
            .unwrap_or_else(|e| panic!("read entry under {prefix}: {e}"))
            .path();
        let name = path
            .file_name()
            .unwrap_or_else(|| panic!("file name under {prefix}"))
            .to_string_lossy()
            .into_owned();

        if path.is_dir() {
            check_declarations(&path, "mod.rs", &format!("{prefix}{name}/"), missing);
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") || name == decl {
            continue;
        }

        let stem = name.trim_end_matches(".rs");
        let declared = src
            .lines()
            .any(|l| l.trim().replace(" ", "") == format!("mod{stem};"));
        if !declared {
            missing.push(format!("{prefix}{stem}.rs"));
        }
    }
}
