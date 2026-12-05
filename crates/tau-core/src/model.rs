//! Message model: roles, content, stop reasons, and the two request/response records a provider
//! round trip exchanges.
//!
//! A field a role does not use is empty — an empty `Vec` or `None`. Core does not reject nonsense
//! combinations (a `Role::User` carrying a `ContentBlock::ToolCall`); an adapter that cannot map one
//! says so in its own error.

/// Who authored a message.
///
/// Chat Completions takes `developer` and `system` as input roles, and `developer` supersedes
/// `system` for o1-and-newer models; Responses keeps both as `EasyInputMessage` roles alongside
/// top-level `instructions`; Anthropic takes only `user`/`assistant` and moves standing rules to a
/// top-level `system`. So core names both and each adapter maps down (or across, for Anthropic).
/// Core synthesises neither (R17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    Developer,
    User,
    Assistant,
    Tool,
}

/// A tool call the model asked for. `args` is the raw JSON the model produced: core never parses or
/// validates it, so malformed arguments are the provider implementation's error to report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: serde_json::Value,
}

/// One part of a message. `#[non_exhaustive]` so image and document parts — which every provider
/// accepts and no requirement here produces — are an additive change, not a breaking one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContentBlock {
    Text(String),
    /// Reasoning. `text` is what a consumer may display, which for Responses is a *summary* and
    /// for Anthropic with the default `display` is empty; `signature` is the opaque payload the
    /// provider requires back (Anthropic `signature`, Responses `encrypted_content`/item `id`) and
    /// core never parses (R23). `redacted` marks a payload the provider filtered.
    Reasoning {
        text: String,
        signature: Option<String>,
        redacted: bool,
    },
    ToolCall(ToolCall),
}

/// Why a round or a turn ended. `#[non_exhaustive]` with `Other` because the providers' sets do not
/// map onto each other; the exact string the provider reported is kept rather than approximated.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StopReason {
    EndTurn,
    ToolUse,
    /// Cut off by an output limit: its tool calls are not executed (R3).
    Length,
    /// A round that ended in failure, with no answer reported: the stream yielded `Err`, or it
    /// ended without a `Completed` (R20). The only failure variant core sets itself.
    Error,
    /// Anything a provider reports that has no variant here, verbatim.
    Other(String),
}

/// One transcript entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
    /// Used by `Role::Tool`: the call this answers.
    pub tool_call_id: Option<String>,
    /// `Role::Assistant` only: why that round ended.
    pub stop: Option<StopReason>,
}

/// What a tool advertises itself as. Dispatch matches on `name` by exact string equality, first
/// registration wins (R3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

/// One provider round trip's input: the transcript as the store held it at the moment of the call,
/// plus every registered tool's spec in registration order (R5, R6, R13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionRequest {
    pub messages: Vec<Message>,
    pub tools: Vec<ToolSpec>,
}

/// A boxed transport error: whatever a provider, a tool, or a store reports.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// What one provider round trip streams to core. Args are whole: dispatch waits for them.
/// `Completed` ends a successful round; core stops polling there (R19).
#[derive(Debug, Clone, PartialEq)]
pub enum ProviderEvent {
    Text(String),
    Thinking(String),
    ToolCall(ToolCall),
    /// The round to record. Its `ToolCall` blocks, not its `stop`, decide whether the loop
    /// continues (R5).
    Completed {
        message: Message,
    },
}

/// What a turn streams to its consumer. The last item on a successful turn is `Answer` (R19).
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Assistant text delta, forwarded as received.
    Text(String),
    /// Reasoning delta, forwarded as received. Forwarding never creates a stored block (R23).
    Thinking(String),
    /// Emitted at dispatch, so its arguments are complete.
    ToolCall(ToolCall),
    /// What core sent back for that call, identical to the stored result's text (R4).
    ToolResult { id: String, content: String },
    /// The recorded message's `Text` blocks concatenated, and its stop, or `EndTurn` when it
    /// reported none; terminal, emitted after its append (R1).
    Answer { text: String, stop: StopReason },
}
