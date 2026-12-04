use std::ops::ControlFlow;

use ziel_agent_core::{Agent, Content, Endpoint, Error, Request, RunEnd, Tool, ToolOutput};

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

fn endpoint() -> Endpoint {
    Endpoint {
        base_url: "https://unused.invalid/v1".into(),
        api_key: String::new(),
        model: "example".into(),
    }
}

fn units_tool() -> Tool {
    Tool::new(
        "display_units",
        "Read the harness's preferred display units",
        serde_json::json!({ "type": "object", "properties": {} }),
        |_| Box::pin(async { Ok(ToolOutput::Text("metric".into())) }),
    )
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn duplicate_tools_are_rejected_before_run() {
    let result = Agent::new(endpoint(), "", vec![units_tool(), units_tool()]);
    assert!(
        matches!(result, Err(Error::InvalidRequest(message)) if message.contains("display_units"))
    );
}

async fn empty_prompt() {
    let agent = Agent::new(endpoint(), "", vec![units_tool()]).expect("example tool is valid");
    let result = agent
        .run(Request::new(Vec::new()), |_| -> ControlFlow<()> {
            panic!("invalid request should not emit events")
        })
        .await;
    assert!(matches!(result, Err(Error::InvalidRequest(_))));

    let result = agent
        .run_with_cancel(
            Request::new(vec![Content::Text("Do not send".into())]),
            || true,
            |_| panic!("a cancelled run should not emit events"),
        )
        .await;
    assert_eq!(result, Ok(RunEnd::Interrupted));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn invalid_request_requires_no_network() {
    futures::executor::block_on(empty_prompt());
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen_test::wasm_bindgen_test]
async fn invalid_request_requires_no_network() {
    empty_prompt().await;
}
