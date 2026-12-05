//! R16 positive control: the three-argument `Agent::new` — provider, store, and a `Config` whose
//! budget the caller names — builds. It runs first so the two compile-fail fixtures below can only
//! ever be read as "the API forbids this", never as "this toolchain compiles nothing".
use tau_core::{Agent, Config, DEFAULT_MAX_CALLS, MemoryStore, Provider};

// Generic, and never instantiated: a generic body is type-checked against its declared bounds at
// definition time, so the `Agent::new` call is checked without the fixture naming a concrete
// `Provider`. Staying at the type level is also what keeps this fixture to one dependency,
// `tau_core`, whatever a live provider impl would reach for.
#[allow(dead_code)]
fn build<P: Provider + 'static>(provider: P) {
    let _agent = Agent::new(
        provider,
        MemoryStore::default(),
        Config::new(DEFAULT_MAX_CALLS),
    );
}

fn main() {}
