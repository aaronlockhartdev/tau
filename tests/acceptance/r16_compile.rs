//! R16: every agent names its own provider-call budget, decided as a compile fact about two named
//! items. One test, three fixture crates, three `cargo check` invocations.
use std::path::{Path, PathBuf};
use std::process::Command;

/// Build a throwaway consumer crate for one program and return its exit code plus stderr.
///
/// Two constraints, both load-bearing:
///  * every fixture manifest carries an empty `[workspace]` table. Measured: a non-member nested
///    inside a workspace fails *either way* with exit 101 — "current package believes it's in a
///    workspace when it's not" — which would fail the positive control for an unrelated reason and
///    let each negative read as a pass.
///  * the `tau-core` path is resolved here rather than from a fixture-relative `../..`, because the
///    fixtures live under `std::env::temp_dir()` (see the test for why they cannot live in the tree).
fn check_fixture(root: &Path, name: &str, program: &str, tau_core: &Path) -> (i32, String) {
    let crate_dir = root.join(name);
    std::fs::create_dir_all(crate_dir.join("src")).expect("create fixture dirs");
    let manifest = format!(
        r#"[package]
name = "{name}"
version = "0.0.0"
edition = "2021"

[workspace]

[dependencies]
tau-core = {{ path = "{}" }}
"#,
        tau_core.display()
    );
    std::fs::write(crate_dir.join("Cargo.toml"), manifest).expect("write fixture manifest");
    std::fs::write(crate_dir.join("src/main.rs"), program).expect("write fixture source");

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let out = Command::new(&cargo)
        .arg("check")
        .arg("--manifest-path")
        .arg(crate_dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(root.join("target").join(name))
        .env_remove("CARGO_MANIFEST_DIR")
        .env("CARGO_TERM_COLOR", "never")
        .output()
        .unwrap_or_else(|err| panic!("run {cargo} check for {name}: {err}"));
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// R16: `Agent::new` takes a `Config` whose `new` names `max_calls`, and `Config` has no `Default`.
///
/// The positive control first: three-argument `Agent::new` with `Config::new(DEFAULT_MAX_CALLS)` must
/// build, or the two negatives below are only a broken toolchain. Then each forbidden path must fail,
/// and fail with the diagnostic that says why — E0061 for the arity, E0599 for the missing `Default`.
///
/// One test rather than three, because each invocation is a fresh compile.
///
/// The scope is what the fixtures can see: these two names. They cannot decide the wider promise
/// that core invents no budget-free way to build an agent — a hypothetical
/// `Agent::with_defaults(provider, store)` would defeat that promise and leave all three fixtures in
/// their expected state. R16 says so itself; no test here reaches for it.
#[test]
fn every_agent_names_its_own_provider_call_budget_R16() {
    let tau_core = tau_core_path();

    let fixtures: &[(&str, &str, FixtureExpect)] = &[
        (
            "positive_three_arg_new",
            r#"
use tau_core::{Agent, Config, MemoryStore, Provider, DEFAULT_MAX_CALLS};

// Generic, and never instantiated: a generic body is type-checked against its declared bounds at
// definition time, so the `Agent::new` call is checked without the fixture needing a concrete
// `Provider` — implementing one would drag `async-trait` and `futures-core` into a generated
// manifest, which is not this test's dependency decision to make.
#[allow(dead_code)]
fn build<P: Provider + 'static>(provider: P) {
    let _agent = Agent::new(provider, MemoryStore::default(), Config::new(DEFAULT_MAX_CALLS));
}

fn main() {}
"#,
            FixtureExpect::Builds,
        ),
        (
            "negative_two_arg_new",
            r#"
use tau_core::{Agent, MemoryStore, Provider};

#[allow(dead_code)]
fn build<P: Provider + 'static>(provider: P) {
    let _agent = Agent::new(provider, MemoryStore::default());
}

fn main() {}
"#,
            FixtureExpect::FailsWith("E0061"),
        ),
        (
            "negative_config_default",
            r#"
use tau_core::Config;

fn main() {
    let _config = Config::default();
}
"#,
            FixtureExpect::FailsWith("E0599"),
        ),
    ];

    // Fixtures go under the temp dir, not beside this file. Measured on this toolchain (see
    // `acceptance.md`): today, with the root `tau` package carrying no `[workspace]` table, a nested
    // fixture builds either way; once the impl stage adds `[workspace] members = ["crates/tau-core"]`
    // to the root, a nested fixture that is not a member fails every compile with exit 101 — "failed
    // searching for potential workspace". The empty `[workspace]` table each manifest writes fixes
    // that, and it is why the positive control is green. Temp dir rather than a tracked directory on
    // top of that: three generated fixture crates would each write a `Cargo.lock` belonging to no
    // workspace member into the tree, and a compile scratch does not belong in git at all.
    let root = std::env::temp_dir().join(format!("tau-r16-{}", std::process::id()));
    // Clear any scratch a crashed run left behind. Only "there was nothing to clear" is a tolerable
    // failure: if the directory is there and will not go, the fixtures below would compile against a
    // mix of what this test wrote and what a previous one left, and the diagnostic would blame R16
    // for a file nobody named. Loud beats quiet here — a red test with the OS error in it.
    if let Err(err) = std::fs::remove_dir_all(&root)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        panic!("clear fixture root {}: {err}", root.display());
    }
    std::fs::create_dir_all(&root).expect("create fixture root");

    let mut failures = Vec::new();
    let mut summary = Vec::new();
    for (name, program, expect) in fixtures {
        let (code, stderr) = check_fixture(&root, name, program, &tau_core);
        summary.push(format!("{name}: exit {code}"));
        match expect {
            FixtureExpect::Builds => {
                if code != 0 {
                    failures.push(format!(
                        "{name}: the positive control failed to build (exit {code}), so the two \
                         negatives below prove nothing about R16:\n{stderr}"
                    ));
                }
            }
            FixtureExpect::FailsWith(diagnostic) => {
                if code == 0 {
                    failures.push(format!(
                        "{name}: this built, so the API offers the budget-free path R16 forbids \
                         (exit {code}):\n{stderr}"
                    ));
                } else if !stderr.contains(diagnostic) {
                    failures.push(format!(
                        "{name}: failed for a reason unrelated to R16 — expected {diagnostic}:\n{stderr}"
                    ));
                }
            }
        }
    }

    let cleaned = std::fs::remove_dir_all(&root).is_ok();
    assert!(
        failures.is_empty(),
        "R16 fixtures (scratch at {}, cleaned: {cleaned}): {}\n{}",
        root.display(),
        summary.join("; "),
        failures.join("\n\n"),
    );
}

enum FixtureExpect {
    Builds,
    FailsWith(&'static str),
}

/// The crate the fixtures compile against: `crates/tau-core` under this package's manifest dir,
/// which is where the spec's `crates` row says it lands. An explicit `TAU_CORE_PATH` overrides it.
///
/// The manifest dir is the right base because the harness is the workspace *root* package: the root
/// `Cargo.toml` declares `name = "tau"`, and the library members land under `crates/` beside
/// `tests/`. `cargo metadata` in this checkout reports the acceptance target's package manifest as
/// the workspace root, and that directory is what `CARGO_MANIFEST_DIR` holds for this target. An
/// earlier `.parent()` here resolved one level too far — `<root>/../crates/tau-core` — and the test
/// could not find the crate in this repo's layout; it passed only in a mirror that nests the harness
/// inside a workspace directory, which the real repo does not do.
///
/// There is no placeholder. If the crate is missing this test fails and says so — a stand-in that
/// happens to have no `Default` on its `Config` would pass R16 without having looked at `tau-core`,
/// which is the false green this suite exists to prevent.
fn tau_core_path() -> PathBuf {
    if let Ok(path) = std::env::var("TAU_CORE_PATH") {
        let path = PathBuf::from(path);
        assert!(
            path.join("Cargo.toml").is_file(),
            "TAU_CORE_PATH={path:?} has no Cargo.toml"
        );
        return path;
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("crates")
        .join("tau-core");
    assert!(
        path.join("Cargo.toml").is_file(),
        "R16 cannot be decided: no tau-core crate at {}. It is asserted by compiling consumers \
         against the real crate, so it needs the real crate. Set TAU_CORE_PATH if it lives elsewhere.",
        path.display()
    );
    path
}
