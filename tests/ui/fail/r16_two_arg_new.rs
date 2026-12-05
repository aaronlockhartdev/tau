//! R16: the two-argument `Agent::new` does not exist — no budget-free path through the constructor.
//! Must fail E0061, the arity diagnostic naming `Agent::new`.
use tau_core::{Agent, MemoryStore, Provider};

#[allow(dead_code)]
fn build<P: Provider + 'static>(provider: P) {
    let _agent = Agent::new(provider, MemoryStore::default());
}

fn main() {}
