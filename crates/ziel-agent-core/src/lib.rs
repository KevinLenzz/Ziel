#![doc = include_str!("../README.md")]

mod runtime;
mod tool;

pub use runtime::Agent;
pub use tool::{Tool, ToolError, ToolErrorKind, ToolFuture, ToolOutput};

/// Connection settings for an OpenAI-compatible Chat Completions endpoint.
/// `base_url` includes the version prefix if the endpoint uses one.
pub struct Endpoint {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

/// History and one pending user turn. The agent retains no history between runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub history: Vec<Message>,
    /// Ordered parts of the new user message. At least one part is required.
    pub prompt: Vec<Content>,
    /// Maximum number of model calls (including the first). `None` is one
    /// call without tools, or the backend's maximum when tools are registered.
    pub max_turns: Option<std::num::NonZeroUsize>,
}

impl Request {
    pub fn new(prompt: Vec<Content>) -> Self {
        Self {
            history: Vec::new(),
            prompt,
            max_turns: None,
        }
    }
}

/// History supplied by the host. Reasoning and tool transcripts from earlier
/// runs are deliberately not part of this API; the backend keeps those only
/// between turns of an active run. Pass system instructions to [`Agent::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    User(Vec<Content>),
    Assistant(String),
}

/// Inline user content. Base64 values must not include a data-URL prefix.
/// A file ID is an opaque reference to a file already uploaded by the host.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Content {
    Text(String),
    Image { media: ImageMedia, base64: String },
    PdfBase64(String),
    FileId(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ImageMedia {
    Png,
    Jpeg,
    Gif,
    Webp,
    Heic,
}

/// Usage for one provider completion, not the cumulative agent run. A zero
/// is preserved when the provider reports it; `None` means it was unreported.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Usage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub cached_input_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
}

/// Non-terminal events. Await [`Agent::run`] for the terminal outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event {
    Text(String),
    ReasoningStarted,
    Reasoning(String),
    ReasoningEnded,
    Usage(Usage),
    /// A batch that executed at least one tool has settled and its results are
    /// committed to history. Emitted once per such batch, before the next model
    /// call. Return `ControlFlow::Break(())` here to end at that boundary.
    ToolBatchCommitted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RunEnd {
    Completed,
    /// The callback asked to stop the stream. No later events are delivered.
    Interrupted,
}

/// Stable error categories without backend types. Provider response bodies are
/// untrusted diagnostic data and may contain sensitive request content.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    InvalidRequest(String),
    UnknownTool {
        name: String,
        available: Vec<String>,
        allowed: Vec<String>,
    },
    Authentication,
    Disconnected,
    Stalled,
    ProviderResponse {
        status: Option<u16>,
        body: String,
    },
    Protocol(String),
    UnexpectedEnd,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidRequest(message) | Self::Protocol(message) => f.write_str(message),
            Self::UnknownTool {
                name,
                available,
                allowed,
            } => write!(
                f,
                "unknown tool `{name}` (registered: {}; allowed: {})",
                available.join(", "),
                allowed.join(", ")
            ),
            Self::Authentication => f.write_str("the provider rejected the API key"),
            Self::Disconnected => f.write_str("the model service connection failed"),
            Self::Stalled => f.write_str("the model service stopped sending data"),
            Self::ProviderResponse {
                status: Some(status),
                ..
            } => {
                write!(f, "the model service returned HTTP {status}")
            }
            Self::ProviderResponse { status: None, .. } => {
                f.write_str("the model service rejected the request")
            }
            Self::UnexpectedEnd => f.write_str("the model stream ended without a final response"),
        }
    }
}

impl std::error::Error for Error {}
