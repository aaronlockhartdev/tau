//! The session-store interface and core's in-process implementation.

use crate::BoxError;
use crate::model::Message;

/// The transcript store. Core keeps no rollback of its own, so these two operations are the whole
/// contract an implementation owes the loop.
pub trait SessionStore {
    /// `Err` leaves the session exactly as it was: no message appended, none altered. Core relies on
    /// this — it has no rollback — so a result whose append failed is absent from `messages` and from
    /// the event stream alike (R19). A fake that pushes then returns `Err` breaks R19 for the wrong
    /// reason.
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError>;

    /// An id that was never appended to reads as an empty transcript, not as an error (R11).
    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError>;
}

/// The in-process store: an append log per session id, read back verbatim (R18).
#[derive(Debug, Default)]
pub struct MemoryStore {
    sessions: std::collections::HashMap<String, Vec<Message>>,
}

impl SessionStore for MemoryStore {
    fn append(&mut self, session: &str, message: &Message) -> Result<(), BoxError> {
        self.sessions
            .entry(session.to_string())
            .or_default()
            .push(message.clone());
        Ok(())
    }

    fn messages(&self, session: &str) -> Result<Vec<Message>, BoxError> {
        // R11: an unseen id is an empty transcript, not an error.
        Ok(self.sessions.get(session).cloned().unwrap_or_default())
    }
}
