//! Opt-in OpenAI-compatible transport. The base is the API root, including `/v1` if
//! required by the service. Construction does not connect and tool events are inert data.
//! A stored `ModelKey` includes the canonical API base URL, but never the API key.
//! Changing the base requires explicit model selection; old keys are not sent to it.
//! Cross-origin browser endpoints must allow CORS for the request headers and expose
//! `Retry-After` to report it. Browsers without streaming Fetch get an explicit error.

use std::{sync::Arc, time::Duration};

use serde_json::json;
use url::{Host, Url};

use crate::provider::{
    ChatMessage, ChatRequest, ErrorKind, ModelDescriptor, ModelKey, Provider, ProviderError,
    ProviderEvent, ProviderFuture, RetryAction, Role, SseDecoder, decode_models,
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const READ_SIZE: usize = 8192;

/// On native, poll this adapter's `Provider` futures only on a blocking worker. The
/// callback methods schedule that work themselves; on Web they spawn local Fetch tasks.
#[derive(Clone)]
pub(crate) struct Endpoint {
    base: Url,
    // Request-time copy shared by in-flight requests; never formatted for diagnostics.
    authorization: Option<Arc<str>>,
}

mod endpoint;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod protocol;
#[cfg(test)]
mod tests;
#[cfg(target_arch = "wasm32")]
mod web;
