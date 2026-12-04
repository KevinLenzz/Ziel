//! Host-owned tool metadata and callbacks. Validation of domain arguments and
//! permission to perform an action belong to the callback, not to the model.

use serde_json::Value;

/// Native hosts can move a run between threads; browser callbacks can await
/// JavaScript futures that are local to the browser thread.
#[cfg(not(target_arch = "wasm32"))]
pub type ToolFuture = futures::future::BoxFuture<'static, Result<ToolOutput, ToolError>>;
#[cfg(target_arch = "wasm32")]
pub type ToolFuture = futures::future::LocalBoxFuture<'static, Result<ToolOutput, ToolError>>;

#[cfg(not(target_arch = "wasm32"))]
type Callback = dyn Fn(Value) -> ToolFuture + Send + Sync;
#[cfg(target_arch = "wasm32")]
type Callback = dyn Fn(Value) -> ToolFuture;

/// The schema and async callback for one model-callable tool. Only tools
/// explicitly supplied to [`crate::Agent::new`] are callable.
pub struct Tool {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) parameters: Value,
    pub(crate) callback: Box<Callback>,
}

impl Tool {
    /// Register a JSON Schema and a callback over owned JSON arguments.
    /// Empty or duplicate names are rejected when constructing the agent.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        parameters: Value,
        callback: impl Fn(Value) -> ToolFuture + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            parameters,
            callback: Box::new(callback),
        }
    }

    /// Browser version of `Tool::new`, accepting local captures and futures.
    #[cfg(target_arch = "wasm32")]
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        parameters: Value,
        callback: impl Fn(Value) -> ToolFuture + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            parameters,
            callback: Box::new(callback),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ToolOutput {
    Text(String),
    Json(Value),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ToolErrorKind {
    InvalidArguments,
    Provider,
    Other,
}

/// Tool failure returned to the model. Do not put secrets in `message`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolError {
    pub kind: ToolErrorKind,
    pub message: String,
}

impl ToolError {
    pub fn new(kind: ToolErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ToolError {}
