//! R16: `Config` has no `Default`, so no agent can end up on a budget nobody wrote down.
//! Must fail E0599, the no-such-method diagnostic naming `Config::default`.
use tau_core::Config;

fn main() {
    let _config = Config::default();
}
