use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use super::review::*;
use super::*;

const WAIT: Duration = Duration::from_secs(10);

fn accept_request(listener: &TcpListener) -> (String, String, TcpStream) {
    let (socket, _) = listener.accept().expect("loopback client connects");
    socket
        .set_read_timeout(Some(WAIT))
        .expect("read timeout is supported");
    let mut reader = BufReader::new(socket);
    let mut headers = String::new();
    loop {
        let len = headers.len();
        assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
        if &headers[len..] == "\r\n" {
            break;
        }
    }
    let lower = headers.to_ascii_lowercase();
    let length = lower
        .lines()
        .find_map(|line| line.strip_prefix("content-length: "))
        .map(|length| length.parse::<usize>().unwrap())
        .unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    (
        lower,
        String::from_utf8(body).expect("request body is UTF-8"),
        reader.into_inner(),
    )
}

#[test]
fn rig_streams_reasoning_separately_from_chat_completions() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (headers, body, mut socket) = accept_request(&listener);
        assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
        assert!(headers.contains("\r\nauthorization: bearer test-key\r\n"));
        assert!(body.contains("\"hello\""), "prompt missing: {body}");
        assert!(body.contains("\"stream\":true"), "stream missing: {body}");
        assert!(
            !body.contains("\"tools\""),
            "web-search tool leaked when the session did not enable it: {body}"
        );
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        for (field, content) in [
            ("reasoning_content", "考虑"),
            ("reasoning_content", "问题"),
            ("content", "你"),
            ("content", "好"),
        ] {
            let chunk = format!(
                "data: {{\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"test-model\",\"choices\":[{{\"index\":0,\"delta\":{{\"{field}\":\"{content}\"}},\"finish_reason\":null}}]}}\n\n"
            );
            socket.write_all(chunk.as_bytes()).unwrap();
            socket.flush().unwrap();
        }
        socket
            .write_all(
                b"data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"test-model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"model\":\"test-model\",\"choices\":[],\"usage\":{\"completion_tokens\":6,\"completion_tokens_details\":{\"reasoning_tokens\":4}}}\n\ndata: [DONE]\n\n",
            )
            .unwrap();
    });

    let (send, events) = mpsc::channel();
    start(
        RunRequest {
            base_url: format!("http://{address}/v1"),
            api_key: "test-key".into(),
            model: "test-model".into(),
            model_label: "Test".into(),
            messages: vec![
                (Role::System, "identity".into()),
                (Role::User, "hello".into()),
            ],
            search: None,
            attachments: RunAttachments::default(),
            pane_control: None,
            terminal_input: false,
            desktop: None,
            workspace: None,
        },
        RunControl::new(None).1,
        move |event| {
            let _ = send.send(event);
        },
    );

    let mut answer = String::new();
    let mut preview = String::new();
    let (mut started, mut ended, mut tokens) = (false, false, None);
    loop {
        match events.recv_timeout(WAIT).expect("runtime emits events") {
            RunEvent::Notice(_) => {}
            RunEvent::Provider(ProviderEvent::Token(text)) => answer.push_str(&text),
            RunEvent::Provider(ProviderEvent::ThinkingStarted) => started = true,
            RunEvent::Provider(ProviderEvent::Thinking(text)) => {
                assert!(started && !ended);
                preview.push_str(&text);
            }
            RunEvent::Provider(ProviderEvent::ThinkingEnded) => ended = true,
            RunEvent::Provider(ProviderEvent::Usage(usage)) => tokens = usage.reasoning_tokens,
            RunEvent::Provider(ProviderEvent::Done { .. }) => break,
            RunEvent::Provider(ProviderEvent::Error(error)) => {
                panic!("runtime failed: {error:?}")
            }
            RunEvent::Provider(ProviderEvent::ToolCall(call)) => {
                panic!("unexpected tool call: {call:?}")
            }
            RunEvent::Provider(ProviderEvent::Sources(_)) => {}
            RunEvent::Steered(_) => panic!("no steer boundary expected"),
        }
    }
    assert!(started && ended);
    assert_eq!(tokens, Some(4));
    assert_eq!(preview, "考虑问题");
    assert_eq!(answer, "你好");
    server.join().unwrap();
}

#[test]
fn cancelling_an_idle_stream_releases_the_worker_without_done() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (release, wait_for_release) = mpsc::channel();
    let server = thread::spawn(move || {
        let (_, _, mut socket) = accept_request(&listener);
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        let delta = text_chunk("chatcmpl-cancel", "partial");
        socket
            .write_all(format!("data: {delta}\n\n").as_bytes())
            .unwrap();
        // The worker must disconnect even though the provider never finished.
        wait_for_release.recv_timeout(WAIT).unwrap();
    });
    let (send, events) = mpsc::channel();
    let (control, task) = RunControl::new(None);
    start(
        RunRequest {
            base_url: format!("http://{address}/v1"),
            api_key: "test-key".into(),
            model: "test-model".into(),
            model_label: "Test".into(),
            messages: vec![(Role::User, "hello".into())],
            search: None,
            attachments: RunAttachments::default(),
            pane_control: None,
            terminal_input: false,
            desktop: None,
            workspace: None,
        },
        task,
        move |event| {
            let _ = send.send(event);
        },
    );
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap(),
        RunEvent::Provider(ProviderEvent::Token(text)) if text == "partial"
    ));
    control.cancel();
    assert!(matches!(
        events.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    release.send(()).unwrap();
    server.join().unwrap();
}

fn write_sse(socket: &mut TcpStream, frames: &[serde_json::Value]) {
    socket
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
    for frame in frames {
        socket
            .write_all(format!("data: {frame}\n\n").as_bytes())
            .unwrap();
    }
    socket.write_all(b"data: [DONE]\n\n").unwrap();
}

fn tool_call_chunk(id: &str, name: &str, query: &str) -> serde_json::Value {
    named_tool_call_chunk(id, name, serde_json::json!({"query": query}))
}

fn start_review_fixture(
    address: std::net::SocketAddr,
    steer: Option<u64>,
) -> (RunControl, mpsc::Receiver<RunEvent>) {
    let base = format!("http://{address}/review/v1");
    let endpoint = provider_transport::Endpoint::new(&base, "review-test-key").unwrap();
    let model = ModelDescriptor {
        key: ModelKey::new(&base, "review-model"),
        vendor: "Test".into(),
        label: "Reviewer".into(),
        capabilities: Default::default(),
    };
    let review = ReviewRequest::authorized(
        &model.key,
        &endpoint,
        &model,
        ReviewPresentation {
            guidance: "fixture guidance".into(),
            heading: "Review by Reviewer".into(),
            question: "original question".into(),
        },
    )
    .unwrap();
    let (control, task) = RunControl::new(steer);
    let (send, events) = mpsc::channel();
    start(
        RunRequest {
            base_url: format!("http://{address}/primary/v1"),
            api_key: "primary-test-key".into(),
            model: "primary-model".into(),
            model_label: "Primary".into(),
            messages: vec![
                (Role::System, "primary-only system data".into()),
                (Role::User, "private history".into()),
                (Role::Assistant, "old answer".into()),
                (
                    Role::User,
                    "original question\nprivate attachment text".into(),
                ),
            ],
            search: None,
            attachments: RunAttachments::default(),
            pane_control: Some(crate::pane_control::Control::new(|| {})),
            terminal_input: false,
            desktop: None,
            workspace: None,
        }
        .with_runtime(RuntimeOptions {
            review: Some(review),
            ..RuntimeOptions::default()
        }),
        task,
        move |event| {
            let _ = send.send(event);
        },
    );
    (control, events)
}

fn answer_primary(listener: &TcpListener) {
    let (headers, body, mut socket) = accept_request(listener);
    assert!(headers.starts_with("post /primary/v1/chat/completions "));
    assert!(headers.contains("\r\nauthorization: bearer primary-test-key\r\n"));
    assert!(body.contains("harness_pane"));
    assert!(body.contains("private history"));
    assert!(body.contains("private attachment text"));
    write_sse(
        &mut socket,
        &[
            text_chunk("primary", "primary answer"),
            finish_chunk("primary", "stop"),
        ],
    );
}

fn accept_reviewer(listener: &TcpListener) -> TcpStream {
    let (headers, body, socket) = accept_request(listener);
    assert!(headers.starts_with("post /review/v1/chat/completions "));
    assert!(headers.contains("\r\nauthorization: bearer review-test-key\r\n"));
    let request: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(request["model"], "review-model");
    assert_eq!(request["stream"], true);
    assert!(
        request.get("tools").is_none(),
        "review must not receive tools"
    );
    let messages = request["messages"].as_array().unwrap();
    assert_eq!(
        messages.len(),
        2,
        "only review guidance and quoted data are sent"
    );
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages[1]["role"], "user");
    assert!(body.contains(REVIEW_DATA_BOUNDARY));
    assert!(body.contains("fixture guidance"));
    for secret in [
        "primary-test-key",
        "primary-only system data",
        "private history",
        "old answer",
        "private attachment text",
    ] {
        assert!(!body.contains(secret));
    }
    let data = &messages[1]["content"];
    let text = if let Some(text) = data.as_str() {
        text
    } else {
        assert_eq!(data.as_array().unwrap().len(), 1);
        data[0]["text"].as_str().unwrap()
    };
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(text).unwrap(),
        serde_json::json!({
            "question": "original question",
            "primary_answer": "primary answer",
            "primary_answer_truncated": false,
        })
    );
    socket
}

#[test]
fn review_streams_after_the_primary_without_history_or_tools() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        answer_primary(&listener);
        write_sse(
            &mut accept_reviewer(&listener),
            &[
                text_chunk("review", "check "),
                text_chunk("review", "complete"),
                finish_chunk("review", "stop"),
            ],
        );
    });
    let (_control, events) = start_review_fixture(address, None);
    let mut text = String::new();
    loop {
        match events.recv_timeout(WAIT).unwrap() {
            RunEvent::Provider(ProviderEvent::Token(delta)) => text.push_str(&delta),
            RunEvent::Provider(ProviderEvent::Done { .. }) => break,
            RunEvent::Provider(ProviderEvent::Error(error)) => {
                panic!("unexpected failure: {error:?}")
            }
            _ => {}
        }
    }
    assert_eq!(
        text,
        "primary answer\n\n---\n\n**Review by Reviewer**\n\ncheck complete"
    );
    assert!(matches!(
        events.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    server.join().unwrap();
}

#[test]
fn a_reviewer_tool_request_fails_without_losing_streamed_text() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        answer_primary(&listener);
        write_sse(
            &mut accept_reviewer(&listener),
            &[
                text_chunk("review", "partial review"),
                named_tool_call_chunk(
                    "review",
                    "harness_pane",
                    serde_json::json!({"action": "list"}),
                ),
                finish_chunk("review", "tool_calls"),
            ],
        );
    });
    let (_control, events) = start_review_fixture(address, None);
    let mut text = String::new();
    let mut failed_notice = false;
    loop {
        match events.recv_timeout(WAIT).unwrap() {
            RunEvent::Provider(ProviderEvent::Token(delta)) => text.push_str(&delta),
            RunEvent::Notice(notice) if notice.kind == NoticeKind::ReviewFailed => {
                assert_eq!(notice.subject, "Reviewer");
                failed_notice = true;
            }
            RunEvent::Provider(ProviderEvent::Error(_)) => break,
            RunEvent::Provider(ProviderEvent::Done { .. }) => {
                panic!("review tool request must not succeed")
            }
            _ => {}
        }
    }
    assert!(failed_notice);
    assert!(text.starts_with("primary answer"));
    assert!(text.ends_with("partial review"));
    assert!(matches!(
        events.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    server.join().unwrap();
}

#[test]
fn the_reviewer_never_follows_a_redirect() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let target = TcpListener::bind("127.0.0.1:0").unwrap();
    let target_address = target.local_addr().unwrap();
    let server = thread::spawn(move || {
        answer_primary(&listener);
        let mut socket = accept_reviewer(&listener);
        write!(socket, "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{target_address}/unexpected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    });
    let (_control, events) = start_review_fixture(address, None);
    let mut notice = false;
    loop {
        match events.recv_timeout(WAIT).unwrap() {
            RunEvent::Notice(reply) if reply.kind == NoticeKind::ReviewFailed => notice = true,
            RunEvent::Provider(ProviderEvent::Error(_)) => break,
            RunEvent::Provider(ProviderEvent::Done { .. }) => {
                panic!("a redirect is not a completed review")
            }
            _ => {}
        }
    }
    assert!(notice);
    assert!(matches!(
        events.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    target.set_nonblocking(true).unwrap();
    assert!(
        matches!(target.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    server.join().unwrap();
}

#[test]
fn primary_failure_or_steer_does_not_contact_the_reviewer() {
    for steer in [None, Some(42)] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (_control, events) = start_review_fixture(address, steer);
        if steer.is_some() {
            answer_primary(&listener);
        } else {
            let (_, _, mut socket) = accept_request(&listener);
            socket
                .write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        }
        loop {
            match events.recv_timeout(WAIT).unwrap() {
                RunEvent::Provider(ProviderEvent::Error(_)) if steer.is_none() => break,
                RunEvent::Steered(row) if Some(row) == steer => break,
                RunEvent::Provider(ProviderEvent::Done { .. } | ProviderEvent::Error(_))
                | RunEvent::Steered(_) => panic!("unexpected terminal before the reviewer"),
                _ => {}
            }
        }
        assert!(matches!(
            events.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        listener.set_nonblocking(true).unwrap();
        assert!(
            matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
        );
    }
}

#[test]
fn in_flight_review_uses_the_same_cancel_and_steer_controls() {
    for cancel in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (release, wait_for_release) = mpsc::channel();
        let server = thread::spawn(move || {
            answer_primary(&listener);
            let mut socket = accept_reviewer(&listener);
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").unwrap();
            let frame = text_chunk("review", "review progress");
            socket
                .write_all(format!("data: {frame}\n\n").as_bytes())
                .unwrap();
            wait_for_release.recv_timeout(WAIT).unwrap();
            if !cancel {
                let frame = finish_chunk("review", "stop");
                socket
                    .write_all(format!("data: {frame}\n\ndata: [DONE]\n\n").as_bytes())
                    .unwrap();
            }
        });
        let (control, events) = start_review_fixture(address, None);
        loop {
            match events.recv_timeout(WAIT).unwrap() {
                RunEvent::Provider(ProviderEvent::Token(delta))
                    if delta.contains("review progress") =>
                {
                    break;
                }
                RunEvent::Provider(ProviderEvent::Done { .. } | ProviderEvent::Error(_))
                | RunEvent::Steered(_) => panic!("expected a live review stream"),
                _ => {}
            }
        }
        if cancel {
            control.cancel();
            assert!(matches!(
                events.recv_timeout(WAIT),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ));
            release.send(()).unwrap();
        } else {
            control.steer(Some(24));
            release.send(()).unwrap();
            assert!(matches!(
                events.recv_timeout(WAIT).unwrap(),
                RunEvent::Steered(24)
            ));
            assert!(matches!(
                events.recv_timeout(WAIT),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ));
        }
        server.join().unwrap();
    }
}

fn named_tool_call_chunk(id: &str, name: &str, arguments: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": 1,
        "model": "test-model",
        "choices": [{
            "index": 0,
            "delta": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "index": 0,
                    "id": format!("call_{id}"),
                    "type": "function",
                    "function": {
                        "name": name,
                        "arguments": arguments.to_string()
                    }
                }]
            },
            "finish_reason": null
        }]
    })
}

fn finish_chunk(id: &str, reason: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": 1,
        "model": "test-model",
        "choices": [{"index": 0, "delta": {}, "finish_reason": reason}]
    })
}

fn text_chunk(id: &str, text: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": 1,
        "model": "test-model",
        "choices": [{"index": 0, "delta": {"content": text}, "finish_reason": null}]
    })
}

/// The session toggle must expose a real `web_search` tool: the model asks
/// for a query, rig runs it against the provider, and the final model
/// request contains the tool result. This is what lets a tool-capable model
/// decide when to search instead of the harness searching every message.
#[test]
fn web_search_tool_runs_and_returns_results_to_the_model() {
    let search_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let search_address = search_listener.local_addr().unwrap();
    let search = thread::spawn(move || {
        let (headers, _body, mut socket) = accept_request(&search_listener);
        assert!(headers.starts_with("get /search http/1.1\r\n"));
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",
            )
            .unwrap();
    });

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let model = thread::spawn(move || {
        let (headers, body, mut socket) = accept_request(&listener);
        assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
        assert!(body.contains("\"tools\""), "tool schema missing: {body}");
        assert!(body.contains("web_search"), "tool name missing: {body}");
        let arguments = serde_json::json!({"query": "rust news"}).to_string();
        let tool_call = serde_json::json!({
            "id": "chatcmpl-1",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "test-model",
            "choices": [{
                "index": 0,
                "delta": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "index": 0,
                        "id": "call_1",
                        "type": "function",
                        "function": {"name": "web_search", "arguments": arguments}
                    }]
                },
                "finish_reason": null
            }]
        });
        let tool_finish = serde_json::json!({
            "id": "chatcmpl-1",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "test-model",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]
        });
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        socket
            .write_all(
                format!("data: {tool_call}\n\ndata: {tool_finish}\n\ndata: [DONE]\n\n").as_bytes(),
            )
            .unwrap();
        drop(socket);

        let (headers, body, mut socket) = accept_request(&listener);
        assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
        assert!(
            body.contains("Search snippet 731"),
            "tool result missing: {body}"
        );
        assert!(
            body.contains("工具结果数据边界"),
            "untrusted tool boundary missing: {body}"
        );
        assert!(
            body.contains("\"role\":\"tool\""),
            "tool message missing: {body}"
        );
        let text = serde_json::json!({
            "id": "chatcmpl-2",
            "object": "chat.completion.chunk",
            "created": 2,
            "model": "test-model",
            "choices": [{"index": 0, "delta": {"content": "OK"}, "finish_reason": null}]
        });
        let finish = serde_json::json!({
            "id": "chatcmpl-2",
            "object": "chat.completion.chunk",
            "created": 2,
            "model": "test-model",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]
        });
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        socket
            .write_all(format!("data: {text}\n\ndata: {finish}\n\ndata: [DONE]\n\n").as_bytes())
            .unwrap();
    });

    let provider = WebProvider {
        id: 1,
        name: "Loopback Search".into(),
        kind: websearch::WebKind::Search,
        endpoint: format!("http://{search_address}/search"),
        api_key: String::new(),
        script: r#"
            fn request(ctx) {
                #{ method: "GET", url: ctx.endpoint, headers: #{}, body: () }
            }
            fn parse(ctx, response) {
                [#{
                    title: "Result",
                    url: "https://example.test/r",
                    snippet: "Search snippet 731",
                    text: "Search snippet 731"
                }]
            }
        "#
        .into(),
    };
    let (send, events) = mpsc::channel();
    start(
        RunRequest {
            base_url: format!("http://{address}/v1"),
            api_key: "test-key".into(),
            model: "test-model".into(),
            model_label: "Test".into(),
            messages: vec![
                (Role::System, "identity".into()),
                (Role::User, "hello".into()),
            ],
            search: Some(SearchRequest { provider }),
            attachments: RunAttachments::default(),
            pane_control: None,
            terminal_input: false,
            desktop: None,
            workspace: None,
        },
        RunControl::new(None).1,
        move |event| {
            let _ = send.send(event);
        },
    );

    let mut answer = String::new();
    let mut sources = Vec::new();
    loop {
        match events.recv_timeout(WAIT).expect("runtime emits events") {
            RunEvent::Notice(_) => {}
            RunEvent::Provider(ProviderEvent::Token(text)) => answer.push_str(&text),
            RunEvent::Provider(
                ProviderEvent::ThinkingStarted
                | ProviderEvent::Thinking(_)
                | ProviderEvent::ThinkingEnded
                | ProviderEvent::Usage(_),
            ) => {}
            RunEvent::Provider(ProviderEvent::Done { .. }) => break,
            RunEvent::Provider(ProviderEvent::Error(error)) => {
                panic!("runtime failed: {error:?}")
            }
            RunEvent::Provider(ProviderEvent::ToolCall(call)) => {
                panic!("unexpected raw tool call: {call:?}")
            }
            RunEvent::Provider(ProviderEvent::Sources(value)) => sources = value,
            RunEvent::Steered(_) => panic!("no steer boundary expected"),
        }
    }
    assert_eq!(answer, "OK");
    assert_eq!(
        sources,
        vec![SourceRef::new("https://example.test/r", "Result")]
    );
    search.join().unwrap();
    model.join().unwrap();
}

/// Native workspace tools are captured in `RunRequest`; a Plan session must
/// expose read-only tools, run them, and wrap the quoted file content with
/// the fixed untrusted-data boundary before the next model turn.
#[test]
fn native_workspace_read_file_round_trips_to_the_model() {
    let serial = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "ziel-workspace-loopback-{}-{serial}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("note.txt"), "workspace secret 481\n").unwrap();
    let access =
        crate::workspace_tools::Access::new(root.clone(), crate::ai_config::Permission::Plan)
            .expect("temporary workspace is usable");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let model = thread::spawn(move || {
        let (headers, body, mut socket) = accept_request(&listener);
        assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
        assert!(
            body.contains("\"read_file\""),
            "tool schema missing: {body}"
        );
        assert!(
            !body.contains("\"shell\""),
            "Plan must not expose shell: {body}"
        );
        write_sse(
            &mut socket,
            &[
                named_tool_call_chunk(
                    "workspace-1",
                    "read_file",
                    serde_json::json!({"path": "note.txt"}),
                ),
                finish_chunk("workspace-1", "tool_calls"),
            ],
        );
        drop(socket);

        let (_headers, body, mut socket) = accept_request(&listener);
        assert!(
            body.contains("workspace secret 481"),
            "tool result missing: {body}"
        );
        assert!(
            body.contains("工具结果数据边界"),
            "untrusted tool boundary missing: {body}"
        );
        write_sse(
            &mut socket,
            &[
                text_chunk("workspace-2", "OK"),
                finish_chunk("workspace-2", "stop"),
            ],
        );
    });

    let (send, events) = mpsc::channel();
    start(
        RunRequest {
            base_url: format!("http://{address}/v1"),
            api_key: "test-key".into(),
            model: "test-model".into(),
            model_label: "Test".into(),
            messages: vec![(Role::User, "read the note".into())],
            search: None,
            attachments: RunAttachments::default(),
            pane_control: None,
            terminal_input: false,
            desktop: None,
            workspace: Some(access),
        },
        RunControl::new(None).1,
        move |event| {
            let _ = send.send(event);
        },
    );

    let mut answer = String::new();
    loop {
        match events.recv_timeout(WAIT).expect("runtime emits events") {
            RunEvent::Provider(ProviderEvent::Token(text)) => answer.push_str(&text),
            RunEvent::Provider(ProviderEvent::Done { .. }) => break,
            RunEvent::Provider(ProviderEvent::Error(error)) => {
                panic!("runtime failed: {error:?}")
            }
            RunEvent::Provider(ProviderEvent::ToolCall(call)) => {
                panic!("unexpected raw tool call: {call:?}")
            }
            RunEvent::Notice(_)
            | RunEvent::Provider(
                ProviderEvent::ThinkingStarted
                | ProviderEvent::Thinking(_)
                | ProviderEvent::ThinkingEnded
                | ProviderEvent::Usage(_)
                | ProviderEvent::Sources(_),
            )
            | RunEvent::Steered(_) => {}
        }
    }
    assert_eq!(answer, "OK");
    model.join().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

/// The pane tool is not a network call: it enqueues a request for the UI
/// thread and awaits the reply. This exercises the whole rig tool round-trip
/// (model call -> tool -> UI bus -> tool result -> next model call).
#[test]
fn pane_tool_round_trips_past_the_old_turn_limit() {
    const TOOL_ROUNDS: usize = 10;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let model = thread::spawn(move || {
        for round in 0..=TOOL_ROUNDS {
            let (headers, body, mut socket) = accept_request(&listener);
            assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
            assert!(body.contains("harness_pane"), "pane tool schema missing");
            let request: serde_json::Value = serde_json::from_str(&body).unwrap();
            let messages = request["messages"].as_array().unwrap();
            assert_eq!(
                messages
                    .iter()
                    .filter(|message| message["role"] == "tool")
                    .count(),
                round
            );
            if round > 0 {
                let last = messages.last().unwrap();
                assert_eq!(last["tool_call_id"], format!("call_chatcmpl-pane-{round}"));
                assert!(
                    last["content"]
                        .as_str()
                        .unwrap()
                        .contains(&format!("UI round {round}"))
                );
            }
            if round < TOOL_ROUNDS {
                let id = format!("chatcmpl-pane-{}", round + 1);
                write_sse(
                    &mut socket,
                    &[
                        named_tool_call_chunk(
                            &id,
                            "harness_pane",
                            serde_json::json!({"action": "list"}),
                        ),
                        finish_chunk(&id, "tool_calls"),
                    ],
                );
                continue;
            }
            write_sse(
                &mut socket,
                &[
                    text_chunk("chatcmpl-pane-final", "OK"),
                    finish_chunk("chatcmpl-pane-final", "stop"),
                ],
            );
        }
    });

    let control = crate::pane_control::Control::new(|| {});
    let (send, events) = mpsc::channel();
    start(
        RunRequest {
            base_url: format!("http://{address}/v1"),
            api_key: "test-key".into(),
            model: "test-model".into(),
            model_label: "Test".into(),
            messages: vec![(Role::User, "which panes are open?".into())],
            search: None,
            attachments: RunAttachments::default(),
            pane_control: Some(control.clone()),
            terminal_input: false,
            desktop: None,
            workspace: None,
        },
        RunControl::new(None).1,
        move |event| {
            let _ = send.send(event);
        },
    );

    let deadline = Instant::now() + WAIT;
    let answered = std::cell::Cell::new(0);
    let mut answer = String::new();
    loop {
        control.answer_pending_for_test(|action| {
            assert_eq!(action, crate::pane_control::Action::List);
            let round = answered.get() + 1;
            answered.set(round);
            Ok(format!("UI round {round}: pane 1, conversation"))
        });
        match events.recv_timeout(Duration::from_millis(20)) {
            Ok(RunEvent::Provider(ProviderEvent::Token(text))) => answer.push_str(&text),
            Ok(RunEvent::Provider(ProviderEvent::Done { .. })) => break,
            Ok(RunEvent::Provider(ProviderEvent::Error(error))) => {
                panic!("runtime failed: {error:?}")
            }
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("runtime dropped its events"),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        assert!(
            Instant::now() < deadline,
            "pane tool round-trip timed out (answered={})",
            answered.get()
        );
    }
    assert_eq!(answer, "OK");
    assert_eq!(answered.get(), TOOL_ROUNDS);
    model.join().unwrap();
}

/// Some models invent a tool name from the conversation. The runtime must
/// retry once with an explicit correction and then execute the right tool.
#[test]
fn an_unknown_tool_name_is_corrected_and_retried_once() {
    let search_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let search_address = search_listener.local_addr().unwrap();
    let search = thread::spawn(move || {
        let (headers, _body, mut socket) = accept_request(&search_listener);
        assert!(headers.starts_with("get /search http/1.1\r\n"));
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",
            )
            .unwrap();
    });

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let model = thread::spawn(move || {
        let (headers, body, mut socket) = accept_request(&listener);
        assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
        assert!(body.contains("web_search"), "tool schema missing: {body}");
        write_sse(
            &mut socket,
            &[
                tool_call_chunk("chatcmpl-bad", "tavily_search", "rust news"),
                finish_chunk("chatcmpl-bad", "tool_calls"),
            ],
        );
        drop(socket);

        let (_headers, body, mut socket) = accept_request(&listener);
        assert!(
            body.contains("tavily_search") && body.contains("唯一可用"),
            "missing correction prompt: {body}"
        );
        assert!(body.contains("web_search"), "tool schema missing: {body}");
        write_sse(
            &mut socket,
            &[
                tool_call_chunk("chatcmpl-good", "web_search", "rust news"),
                finish_chunk("chatcmpl-good", "tool_calls"),
            ],
        );
        drop(socket);

        let (_headers, body, mut socket) = accept_request(&listener);
        assert!(
            body.contains("Search snippet 731"),
            "tool result missing: {body}"
        );
        write_sse(
            &mut socket,
            &[
                text_chunk("chatcmpl-final", "OK"),
                finish_chunk("chatcmpl-final", "stop"),
            ],
        );
    });

    let provider = WebProvider {
        id: 1,
        name: "Loopback Search".into(),
        kind: websearch::WebKind::Search,
        endpoint: format!("http://{search_address}/search"),
        api_key: String::new(),
        script: r#"
            fn request(ctx) {
                #{ method: "GET", url: ctx.endpoint, headers: #{}, body: () }
            }
            fn parse(ctx, response) {
                [#{
                    title: "Result",
                    url: "https://example.test/r",
                    snippet: "Search snippet 731",
                    text: "Search snippet 731"
                }]
            }
        "#
        .into(),
    };
    let (send, events) = mpsc::channel();
    start(
        RunRequest {
            base_url: format!("http://{address}/v1"),
            api_key: "test-key".into(),
            model: "test-model".into(),
            model_label: "Test".into(),
            messages: vec![
                (Role::System, "identity".into()),
                (Role::User, "hello".into()),
            ],
            search: Some(SearchRequest { provider }),
            attachments: RunAttachments::default(),
            pane_control: None,
            terminal_input: false,
            desktop: None,
            workspace: None,
        },
        RunControl::new(None).1,
        move |event| {
            let _ = send.send(event);
        },
    );

    let mut answer = String::new();
    let mut sources = Vec::new();
    loop {
        match events.recv_timeout(WAIT).expect("runtime emits events") {
            RunEvent::Notice(_) => {}
            RunEvent::Provider(ProviderEvent::Token(text)) => answer.push_str(&text),
            RunEvent::Provider(
                ProviderEvent::ThinkingStarted
                | ProviderEvent::Thinking(_)
                | ProviderEvent::ThinkingEnded
                | ProviderEvent::Usage(_),
            ) => {}
            RunEvent::Provider(ProviderEvent::Done { .. }) => break,
            RunEvent::Provider(ProviderEvent::Error(error)) => {
                panic!("runtime failed: {error:?}")
            }
            RunEvent::Provider(ProviderEvent::ToolCall(call)) => {
                panic!("unexpected raw tool call: {call:?}")
            }
            RunEvent::Provider(ProviderEvent::Sources(value)) => sources = value,
            RunEvent::Steered(_) => panic!("no steer boundary expected"),
        }
    }
    assert_eq!(answer, "OK");
    assert_eq!(
        sources,
        vec![SourceRef::new("https://example.test/r", "Result")]
    );
    search.join().unwrap();
    model.join().unwrap();
}

/// A steer target authorized before the run ends it at the committed tool
/// batch: the search result is delivered as sources, no final answer is
/// fabricated, and the second completion is never requested.
#[test]
fn a_steer_signal_ends_the_run_after_the_tool_batch_commits() {
    let search_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let search_address = search_listener.local_addr().unwrap();
    let search = thread::spawn(move || {
        let (headers, _body, mut socket) = accept_request(&search_listener);
        assert!(headers.starts_with("get /search http/1.1\r\n"));
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",
            )
            .unwrap();
    });

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let model = thread::spawn(move || {
        let (_headers, _body, mut socket) = accept_request(&listener);
        write_sse(
            &mut socket,
            &[
                tool_call_chunk("chatcmpl-steer", "web_search", "rust news"),
                finish_chunk("chatcmpl-steer", "tool_calls"),
            ],
        );
        // The run must not ask for another completion after steering.
    });

    let provider = WebProvider {
        id: 1,
        name: "Loopback Search".into(),
        kind: websearch::WebKind::Search,
        endpoint: format!("http://{search_address}/search"),
        api_key: String::new(),
        script: r#"
            fn request(ctx) {
                #{ method: "GET", url: ctx.endpoint, headers: #{}, body: () }
            }
            fn parse(ctx, response) {
                [#{
                    title: "Result",
                    url: "https://example.test/r",
                    snippet: "Search snippet 731",
                    text: "Search snippet 731"
                }]
            }
        "#
        .into(),
    };
    let (send, events) = mpsc::channel();
    let (control, task) = RunControl::new(Some(7));
    start(
        RunRequest {
            base_url: format!("http://{address}/v1"),
            api_key: "test-key".into(),
            model: "test-model".into(),
            model_label: "Test".into(),
            messages: vec![(Role::User, "hello".into())],
            search: Some(SearchRequest { provider }),
            attachments: RunAttachments::default(),
            pane_control: None,
            terminal_input: false,
            desktop: None,
            workspace: None,
        },
        task,
        move |event| {
            let _ = send.send(event);
        },
    );

    let mut sources = Vec::new();
    let mut terminal = None;
    while let Ok(event) = events.recv_timeout(WAIT) {
        match event {
            RunEvent::Provider(ProviderEvent::Sources(value)) => sources = value,
            RunEvent::Provider(ProviderEvent::Token(text)) => {
                panic!("no answer may be produced after a steer: {text}")
            }
            RunEvent::Provider(ProviderEvent::Done { .. }) => {
                panic!("the run must end at the steer boundary, not a finished reply")
            }
            RunEvent::Provider(ProviderEvent::Error(error)) => {
                panic!("runtime failed: {error:?}")
            }
            RunEvent::Provider(_) | RunEvent::Notice(_) => {}
            RunEvent::Steered(row) => {
                terminal = Some(row);
                break;
            }
        }
    }
    assert_eq!(terminal, Some(7));
    assert_eq!(
        sources,
        vec![SourceRef::new("https://example.test/r", "Result")]
    );
    drop(control);
    search.join().unwrap();
    model.join().unwrap();
}
