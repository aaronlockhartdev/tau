//! The provider and tool interfaces.

use crate::model::{CompletionRequest, ProviderEvent, ToolSpec};
use crate::{BoxError, BoxStream};

/// One model round trip.
///
/// `Send + Sync` is on the trait rather than spelled out at each use, so an `Agent` holding one is
/// shareable through the `Arc` that [`Agent::prompt`](crate::Agent::prompt) needs (R22).
#[async_trait::async_trait]
pub trait Provider: Send + Sync {
    /// A provider applies back-pressure: read the next SSE frame on demand, or
    /// bridge through a *bounded* channel. It must not buffer unbounded frames behind
    /// the stream — core is pull, so a slow consumer stalls the poll, not core's queue.
    async fn complete(
        &self,
        req: &CompletionRequest,
    ) -> Result<BoxStream<'static, Result<ProviderEvent, BoxError>>, BoxError>;
}

/// One capability the model may call.
#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;

    /// `Err` text becomes this call's result (R8); it does not end the turn (R14).
    async fn call(&self, args: &serde_json::Value) -> Result<String, BoxError>;
}
