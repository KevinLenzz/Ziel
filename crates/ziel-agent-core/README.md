# ziel-agent-core

Run a streaming OpenAI-compatible agent from a Rust harness on Linux or in the browser. The host supplies the endpoint, prompt, history, and permitted tools. This crate does not load settings, retain transcripts, schedule jobs, or register tools of its own. To use it from another project, add a Cargo path dependency pointing to `crates/ziel-agent-core` in a Ziel checkout. The example also uses `serde_json` to describe its tool schema.

```rust,no_run
use std::ops::ControlFlow;
use ziel_agent_core::{Agent, Content, Endpoint, Error, Event, Request, RunEnd, Tool, ToolOutput};

async fn ask(
    endpoint: Endpoint,
    question: String,
    mut on_text: impl FnMut(String),
) -> Result<RunEnd, Error> {
    let tool = Tool::new(
        "display_units",
        "Read this harness's preferred display units",
        serde_json::json!({ "type": "object", "properties": {} }),
        |_| Box::pin(async { Ok(ToolOutput::Text("metric".into())) }),
    );
    let agent = Agent::new(endpoint, "Prefer concise answers.", vec![tool])?;
    agent
        .run(Request::new(vec![Content::Text(question)]), |event| {
            match event {
                Event::Text(text) => on_text(text),
                Event::ToolBatchCommitted => { /* return Break(()) here to steer */ }
                _ => {} // Reasoning and per-completion usage are separate from the answer.
            }
            ControlFlow::Continue(())
        })
        .await
}
```

Use your executor on native or `spawn_local` from `wasm-bindgen-futures` in a browser (the endpoint must allow the browser origin via CORS). Keep long synchronous operations outside the callback on Web. To stop an idle run, race or wrap the run future with your executor's cancellation primitive, such as `futures::future::Abortable`. Use `Agent::run_with_cancel` with a host signal to also check for cancellation between backend items, including before a tool starts. Dropping the future stops the stream, but cannot undo a tool action already dispatched to the host or preempt blocking Rust code. To stop at a committed batch instead, return `ControlFlow::Break(())` when that event arrives. Completion, interruption, and failure are distinct return values, not extra events.

The endpoint adapter currently supports OpenAI-compatible Chat Completions and the DeepSeek host dialect. Images, inline PDFs, and provider file IDs require endpoint support. Uploads, replay/retry policy, attachment fallback, tool authorization, credential storage, and any user-visible side effects are the consuming harness's responsibility. Set `Request::max_turns` to a nonzero budget when your harness needs a bound on tool loops.

Use `Agent::new_direct(endpoint, preamble, tools)` on native when a model request must not use an ambient HTTP proxy or follow any redirect. Redirect responses (including 307 and 308) are returned as provider errors; neither the payload nor its credentials are sent to the redirect target. The policy covers model requests, not I/O performed by host tools. The ordinary `Agent::new` retains Rig's default transport policy.

`new_direct` is not available on `wasm32-unknown-unknown`: the bundled reqwest browser client leaves redirect handling to Fetch and has no API to set `redirect: "error"`. A browser host that needs this guarantee must use a transport that sets that option before sending, as Ziel's browser reviewer does.

Run the standalone tests from the workspace root:

- `cargo test -p ziel-agent-core --target x86_64-unknown-linux-gnu`
- `cargo test -p ziel-agent-core --target wasm32-unknown-unknown` (browser runner configured by the workspace)
