//! Acceptance tests for `tau_core`. One directory per subsystem, mirroring `.agents/memories/`:
//! `tau-core.md` ↔ `tau_core/`. Hyphens are not legal in a Rust module name, so the mirror is exact
//! except for that.
//!
//! `main.rs` declares this file, and the guard there descends into this directory: a `.rs` file here
//! that `mod.rs` does not name is never compiled, which is the silent green that guard exists to
//! catch.
//!
//! Fixtures first: every other file is a module of fakes over `tau_core`'s public surface. The suite
//! was written before `crates/tau-core` landed, when the whole target failing to compile was the
//! stage's expected state.
//!
//! A subsystem-scoped run needs no grep: `cargo nextest run --test acceptance tau_core::`.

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
